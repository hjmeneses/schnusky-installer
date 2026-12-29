//! La ventana.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, ProgressBar, RichText, ScrollArea, Stroke, Vec2,
};

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};

use crate::cli::{Args, engine_text};
use crate::i18n::Lang;
use crate::index::{self, Index, Item};
use crate::job::{self, Act, Step};
use crate::obs::State;
use crate::ops;
use crate::packs::{ENGINE, ENGINE_PAGE};
use crate::place::{Places, done_text, missing_obs};
use crate::settings::Settings;
use crate::win;

const BG: Color32 = Color32::from_rgb(0x17, 0x18, 0x1c);
const CARD: Color32 = Color32::from_rgb(0x21, 0x23, 0x29);
const CARD_ON: Color32 = Color32::from_rgb(0x2b, 0x2a, 0x2a);
const LINE: Color32 = Color32::from_rgb(0x34, 0x37, 0x40);
const TEXT: Color32 = Color32::from_rgb(0xec, 0xed, 0xf0);
const DIM: Color32 = Color32::from_rgb(0xa2, 0xa7, 0xb3);
const AMBER: Color32 = Color32::from_rgb(0xf5, 0xb0, 0x41);
const INK: Color32 = Color32::from_rgb(0x1d, 0x16, 0x08);
const GREEN: Color32 = Color32::from_rgb(0x7c, 0xc9, 0x8f);
const RED: Color32 = Color32::from_rgb(0xf0, 0x8a, 0x7e);

const POLL: Duration = Duration::from_secs(1);

const SHADERS: &str = "shaders";
const GROUPS: [(&str, &str, &str); 6] = [
    ("", "Todo", "All"),
    ("effects", "Efectos", "Effects"),
    ("sources", "Fuentes", "Sources"),
    ("voice", "Voz", "Voice"),
    ("tools", "Herramientas", "Tools"),
    (SHADERS, "Shaders", "Shaders"),
];

struct Job {
    /// Se cierra cuando ya no hay más que hacer.
    rx: Receiver<Step>,
    act: Act,
    total: u64,
    now: Step,
}

struct App {
    args: Args,
    lang: Lang,
    index: Index,
    places: Places,
    states: Vec<State>,
    ticked: BTreeSet<String>,
    group: &'static str,
    newer: Option<Receiver<Option<Index>>>,
    job: Option<Job>,
    /// Lo que se hará en cuanto cierren OBS.
    waiting: Option<Act>,
    confirm_remove: bool,
    open: bool,
    polled: Instant,
    /// Por plugin, en qué quedó la última acción.
    results: Vec<(String, Result<String, String>)>,
    /// Los que Windows no dejará cambiar sin un administrador.
    admin: BTreeSet<String>,
}

pub fn run(args: Args) -> Result<(), String> {
    let index = args.load_index()?;
    let places = args.places()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .unwrap_or_default(),
            )
            .with_inner_size([860.0, 720.0])
            .with_min_inner_size([620.0, 420.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: graphics(),
        ..Default::default()
    };
    eframe::run_native(
        "Schnusky Installer",
        options,
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            Ok(Box::new(App::new(args, index, places, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| e.to_string())
}

/// Direct3D 12 y no OpenGL: el OpenGL depende del controlador de cada tarjeta, y el de Intel cerraba el
/// programa dentro de Windows Sandbox. Para Direct3D, Windows trae además su propio dibujante por software.
fn graphics() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.power_preference = wgpu::PowerPreference::LowPower;
    // Sin esto aparta cientos de MB por adelantado, como si fuera un juego
    let describe = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..describe(adapter)
    });
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

fn style(ctx: &egui::Context) {
    // La letra de Windows; si no estuviera, queda la que trae egui
    let mut fonts = FontDefinitions::default();
    for (name, file, family) in [
        ("segoe", "segoeui.ttf", FontFamily::Proportional),
        ("segoe-bold", "seguisb.ttf", FontFamily::Name("bold".into())),
    ] {
        let mut list = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        if let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            list.insert(0, name.into());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = LINE;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = AMBER;
    v.selection.bg_fill = AMBER;
    v.selection.stroke = Stroke::new(1.0, INK);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(7);
        w.expansion = 0.0;
    }
    v.widgets.inactive.weak_bg_fill = LINE;
    v.widgets.inactive.bg_fill = LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, DIM);
    v.widgets.active.bg_stroke = Stroke::new(1.0, AMBER);
    ctx.set_visuals_of(egui::Theme::Dark, v);

    let mut s = (*ctx.style_of(egui::Theme::Dark)).clone();
    s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    s.spacing.button_padding = Vec2::new(14.0, 7.0);
    s.spacing.icon_width = 20.0;
    s.spacing.icon_width_inner = 12.0;
    s.interaction.selectable_labels = false; // que el clic llegue al renglón
    s.text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.5));
    s.text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.5));
    ctx.set_style_of(egui::Theme::Dark, s);
}

fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name("bold".into())))
}

fn primary(text: String) -> Button<'static> {
    Button::new(bold(text, 14.5).color(INK)).fill(AMBER)
}

fn check_box(ui: &mut egui::Ui, usable: bool, on: &mut bool, name: &str) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for w in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
        ] {
            w.corner_radius = CornerRadius::same(5);
            if *on {
                w.bg_fill = AMBER;
                w.fg_stroke = Stroke::new(2.5, INK);
            } else {
                w.bg_fill = BG;
                w.bg_stroke = Stroke::new(1.0, DIM);
            }
        }
        let check = ui.add_enabled(usable, egui::Checkbox::without_text(on));
        check.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, usable, *on, name));
        check
    })
    .inner
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

impl App {
    fn new(args: Args, index: Index, places: Places, ctx: &egui::Context) -> App {
        // Se abre con la lista que trae el programa; la publicada llega en segundo plano
        let newer = args.index.is_none().then(|| {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let than = index.generated.clone();
            std::thread::spawn(move || {
                let _ = tx.send(index::fetch(&than));
                ctx.request_repaint();
            });
            rx
        });
        let mut app = App {
            lang: args.lang(),
            args,
            index,
            open: places.obs.running(),
            places,
            states: Vec::new(),
            ticked: BTreeSet::new(),
            group: "",
            newer,
            job: None,
            waiting: None,
            confirm_remove: false,
            polled: Instant::now(),
            results: Vec::new(),
            admin: BTreeSet::new(),
        };
        app.read_states();
        app.tick_first();
        app
    }

    fn read_states(&mut self) {
        self.states = self
            .index
            .items
            .iter()
            .map(|i| self.places.state(i))
            .collect();
        self.admin = self
            .index
            .items
            .iter()
            .filter(|i| self.places.needs_admin(i))
            .map(|i| i.id.clone())
            .collect();
    }

    /// Al abrir, sale marcado lo que hay que actualizar o arreglar.
    fn tick_first(&mut self) {
        self.ticked = self
            .rows()
            .filter(|(i, s)| **s != State::Missing && self.places.can_install(i, s))
            .map(|(i, _)| i.id.clone())
            .collect();
    }

    fn rows(&self) -> impl Iterator<Item = (&Item, &State)> {
        self.index.items.iter().zip(&self.states)
    }

    /// Lo marcado a lo que se le puede hacer eso.
    fn chosen(&self, act: Act) -> Vec<Item> {
        self.rows()
            .filter(|(i, _)| self.ticked.contains(&i.id))
            .filter(|(i, s)| match act {
                Act::Install => self.places.can_install(i, s),
                Act::Remove => s.installed(),
            })
            .map(|(i, _)| i.clone())
            .collect()
    }

    fn ask(&mut self, act: Act, ctx: &egui::Context) {
        self.confirm_remove = false;
        self.open = self.places.obs.running();
        // Los shaders se cambian con OBS abierto; las DLL no
        if self.open && self.chosen(act).iter().any(Item::is_plugin) {
            self.waiting = Some(act);
        } else {
            self.start(act, ctx);
        }
    }

    fn start(&mut self, act: Act, ctx: &egui::Context) {
        self.waiting = None;
        let items = self.chosen(act);
        if items.is_empty() {
            return;
        }
        self.results.clear();
        let (tx, rx) = channel();
        self.job = Some(Job {
            rx,
            act,
            total: items.iter().map(Item::size).sum(),
            now: Step::Placing,
        });
        let places = self.places.clone();
        let lang = self.lang;
        let ctx = ctx.clone();
        let window = win::active_window();
        let custom = self.args.obs.clone();
        std::thread::spawn(move || {
            let elevate = |ids: &[&str]| {
                let mut args = vec!["--clear".to_string(), ids.join(",")];
                if let Some(dir) = custom {
                    args.extend(["--obs".into(), dir.display().to_string()]);
                }
                win::run_as_admin(&args, window)
            };
            job::run(&places, act, &items, lang, elevate, &|step| {
                let _ = tx.send(step);
                ctx.request_repaint();
            });
            drop(tx);
            ctx.request_repaint();
        });
    }

    fn receive(&mut self) {
        let Some(job) = &mut self.job else { return };
        let mut changed = false;
        let end = loop {
            match job.rx.try_recv() {
                Ok(Step::Done(id, result)) => {
                    changed = true;
                    let shown = match result {
                        Ok(files) => {
                            self.ticked.remove(&id);
                            Ok(done_text(job.act == Act::Install, &files, self.lang))
                        }
                        Err(e) => Err(e.text(self.lang)),
                    };
                    self.results.push((id, shown));
                }
                Ok(step) => job.now = step,
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        if end {
            self.job = None;
        }
        if changed {
            self.read_states();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.newer
            && let Ok(found) = rx.try_recv()
        {
            self.newer = None;
            // Con algo en marcha o ya elegido, la lista no cambia bajo el mouse
            if let Some(index) = found
                && self.job.is_none()
                && self.waiting.is_none()
            {
                self.index = index;
                self.read_states();
                self.tick_first();
            }
        }
        self.receive();
        if self.polled.elapsed() >= POLL {
            self.polled = Instant::now();
            self.open = self.places.obs.running();
            if self.job.is_none() {
                self.read_states();
            }
        }
        if let Some(act) = self.waiting
            && !self.open
        {
            self.start(act, ctx);
        }
        ctx.request_repaint_after(POLL);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        ui.horizontal(|ui| {
            ui.label(bold("Schnusky Installer", 23.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, color) = match (self.places.obs.version, &self.places.obs.dir) {
                    (_, None) => (missing_obs(l).into(), RED),
                    (None, _) => ("OBS".to_string(), DIM),
                    (Some(v), _) => (format!("OBS {}.{}.{}", v[0], v[1], v[2]), DIM),
                };
                ui.label(RichText::new(text).color(color))
                    .on_hover_text(self.places.obs.plugins.display().to_string());
                // Dice el otro idioma, en ese idioma
                let other = Button::new(RichText::new(l.t("English", "Español")).size(13.0));
                let idle = self.job.is_none();
                if ui.add_enabled(idle, other.small()).clicked() {
                    self.lang = l.other();
                    self.results.clear();
                    Settings::change(|s| s.lang = Some(self.lang));
                }
            });
        });
        if let Some(new) = self.index.installer.as_ref().filter(|i| i.is_newer()) {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} {}",
                    l.t(
                        "Hay una versión nueva de este instalador:",
                        "There is a new version of this installer:"
                    ),
                    new.version
                ));
                if ui.link(l.t("Descargarla", "Download it")).clicked() {
                    win::open(&new.page);
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (id, es, en) in GROUPS {
                let on = self.group == id;
                let text = RichText::new(l.t(es, en)).color(if on { INK } else { TEXT });
                let button = Button::new(text)
                    .fill(if on { AMBER } else { Color32::TRANSPARENT })
                    .corner_radius(CornerRadius::same(16));
                if ui.add(button).clicked() {
                    self.group = id;
                }
            }
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        let busy = self.job.is_some() || self.waiting.is_some();
        let mut toggled = None;
        for (item, state) in self.rows() {
            if !self.group.is_empty() && item.group != self.group {
                continue;
            }
            let usable = !busy && (state.installed() || self.places.can_install(item, state));
            let mut on = self.ticked.contains(&item.id);
            let frame = Frame::new()
                .fill(if on { CARD_ON } else { CARD })
                .stroke(Stroke::new(1.0, if on { AMBER } else { LINE }))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10));
            let row = egui::UiBuilder::new()
                .id_salt(&item.id)
                .sense(egui::Sense::click());
            let row = ui.scope_builder(row, |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let check = check_box(ui, usable, &mut on, item.name.get(l));
                        if check.changed() {
                            toggled = Some((item.id.clone(), on));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.status(ui, item, state);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                self.about(ui, item, state);
                            });
                        });
                    });
                });
            });
            if usable && row.response.clicked() {
                toggled = Some((item.id.clone(), !on));
            }
        }
        if let Some((id, on)) = toggled {
            self.confirm_remove = false;
            if on {
                self.ticked.insert(id);
            } else {
                self.ticked.remove(&id);
            }
        }
    }

    fn about(&self, ui: &mut egui::Ui, item: &Item, state: &State) {
        let l = self.lang;
        let small = |text: &str, color| RichText::new(text).color(color).size(13.5);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(bold(item.name.get(l), 15.5));
        ui.label(small(item.about.get(l), DIM));
        match self.results.iter().find(|(id, _)| *id == item.id) {
            Some((_, Ok(text))) => {
                ui.label(small(text, GREEN));
            }
            Some((_, Err(text))) => {
                ui.label(small(text, RED));
            }
            None if *state == State::Legacy => {
                ui.label(small(
                    l.t(
                        "Está en la carpeta de OBS, donde se instalaba antes. Al actualizar se cambia de lugar.",
                        "It is in the OBS folder, where it used to be installed. Updating moves it.",
                    ),
                    AMBER,
                ));
            }
            None if matches!(state, State::Double(_)) => {
                ui.label(small(
                    l.t(
                        "Está dos veces y OBS puede cargar la vieja. Al actualizar queda solo la nueva.",
                        "It is installed twice and OBS may load the old one. Updating leaves only the new one.",
                    ),
                    AMBER,
                ));
            }
            None => {}
        }
        if item.is_plugin() || !state.installed() {
            return;
        }
        if self.group != SHADERS && self.places.lacks_engine(item) {
            ui.label(small(engine_text(l), RED));
        }
        ui.horizontal(|ui| {
            // Los nombres en inglés viven en en/
            let folder = self.places.packs.folder(&item.id);
            let folder = Some(folder.join(l.t("", "en")))
                .filter(|f| f.is_dir())
                .unwrap_or(folder);
            if ui.link(l.t("Abrir carpeta", "Open folder")).clicked() {
                win::open(&folder);
            }
            let copy = ui.link(l.t("Copiar ruta", "Copy path")).on_hover_text(l.t(
                "Pégala en la ventana de archivos de OBS",
                "Paste it in the OBS file window",
            ));
            if copy.clicked() {
                ui.ctx().copy_text(folder.display().to_string());
            }
        });
    }

    /// Arriba de los packs: dónde se guardan y si falta el plugin que los dibuja.
    fn shaders_card(&mut self, ui: &mut egui::Ui) {
        let l = self.lang;
        ui.horizontal(|ui| {
            ui.label(RichText::new(l.t("Se guardan en", "They are kept in")).color(DIM));
            ui.label(self.places.packs.dir.display().to_string());
            let change = Button::new(l.t("Cambiar", "Change")).small();
            let change = ui
                .add_enabled(self.job.is_none(), change)
                .on_hover_text(l.t(
                    "Lo ya instalado se queda donde está, porque OBS lo busca ahí",
                    "What is already installed stays where it is, because OBS looks for it there",
                ));
            if change.clicked()
                && let Some(dir) = rfd::FileDialog::new()
                    .set_directory(&self.places.packs.dir)
                    .pick_folder()
            {
                self.places.packs.choose(dir);
                self.read_states();
            }
        });
        if self.places.obs.dir.is_some() && !self.places.obs.has(ENGINE) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(engine_text(l)).color(RED));
                if ui.link(l.t("Abrir su página", "Open its page")).clicked() {
                    win::open(ENGINE_PAGE);
                }
            });
        }
        ui.add_space(4.0);
    }

    /// A la derecha de cada renglón: la versión y qué falta hacer.
    fn status(&self, ui: &mut egui::Ui, item: &Item, state: &State) {
        let l = self.lang;
        ui.allocate_ui_with_layout(Vec2::new(150.0, 40.0), Layout::top_down(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let new = &item.version;
            // Si falta OBS ya se dice arriba, una sola vez
            let obs = self.places.obs.dir.is_some();
            let needs = self.places.needs(item, l).filter(|_| obs);
            let (top, bottom, color) = match state {
                _ if needs.is_some() => (new.clone(), needs.unwrap_or_default(), RED),
                State::Missing => (
                    new.clone(),
                    format!(
                        "{} · {}",
                        l.t("Sin instalar", "Not installed"),
                        megabytes(item.size())
                    ),
                    DIM,
                ),
                State::Unknown => (
                    format!("? → {new}"),
                    if item.is_plugin() {
                        l.t("Versión desconocida", "Unknown version").into()
                    } else {
                        l.t("Le faltan archivos", "Files are missing").into()
                    },
                    AMBER,
                ),
                State::Outdated(v) => (
                    format!("{v} → {new}"),
                    l.t("Hay actualización", "Update available").into(),
                    AMBER,
                ),
                State::Current(v) => (v.clone(), l.t("Al día", "Up to date").into(), GREEN),
                State::Newer(v) => (
                    v.clone(),
                    l.t("Versión de prueba", "Test build").into(),
                    DIM,
                ),
                State::Legacy => (
                    format!("? → {new}"),
                    l.t("Copia vieja", "Old copy").into(),
                    AMBER,
                ),
                State::Double(v) => (
                    if v == new {
                        new.clone()
                    } else {
                        format!("{v} → {new}")
                    },
                    l.t("Dos copias", "Two copies").into(),
                    AMBER,
                ),
            };
            let link = egui::Label::new(RichText::new(top).size(14.0))
                .selectable(false)
                .sense(egui::Sense::click());
            let link = ui
                .add(link)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(l.t("Ver las notas de la versión", "See the release notes"));
            if link.clicked() {
                win::open(&item.page);
            }
            ui.label(RichText::new(bottom).color(color).size(12.5));
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let l = self.lang;
        if let Some(job) = &self.job {
            match &job.now {
                Step::Download(id, bytes) if job.act == Act::Install => {
                    let item = self.index.items.iter().find(|i| i.id == *id);
                    ui.label(format!(
                        "{} {} · {} {} {}",
                        l.t("Bajando", "Downloading"),
                        item.map_or(id.as_str(), |i| i.name.get(l)),
                        megabytes(*bytes),
                        l.t("de", "of"),
                        megabytes(job.total),
                    ));
                    let part = *bytes as f32 / job.total.max(1) as f32;
                    ui.add(ProgressBar::new(part).fill(AMBER).desired_height(8.0));
                }
                step => {
                    let text = match (step, job.act) {
                        (Step::Admin, _) => l.t(
                            "Acepta el permiso que pide Windows para sacar la copia anterior",
                            "Accept the Windows prompt to take the previous copy out",
                        ),
                        (_, Act::Install) => l.t("Instalando", "Installing"),
                        (_, Act::Remove) => l.t("Quitando", "Removing"),
                    };
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(bold(text, 15.0));
                    });
                }
            }
            return;
        }
        if self.waiting.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(bold(
                    l.t("Cierra OBS y sigo solo", "Close OBS and I will carry on"),
                    15.0,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(l.t("Cancelar", "Cancel")).clicked() {
                        self.waiting = None;
                    }
                });
            });
            return;
        }
        let install = self.chosen(Act::Install);
        let remove = self.chosen(Act::Remove);
        if self.confirm_remove && !remove.is_empty() {
            let names: Vec<&str> = remove.iter().map(|i| i.name.get(l)).collect();
            ui.label(bold(
                format!("{} {}?", l.t("¿Quitar", "Remove"), names.join(", ")),
                15.0,
            ));
            ui.horizontal(|ui| {
                let text = if remove.iter().any(|i| !i.is_plugin()) {
                    l.t(
                        "Quedan en un respaldo. Los filtros de OBS que usen esos shaders dejarán de verse.",
                        "They are kept in a backup. OBS filters using those shaders will stop working.",
                    )
                } else {
                    l.t(
                        "Quedan en un respaldo y su configuración no se borra.",
                        "They are kept in a backup and their settings are not deleted.",
                    )
                };
                ui.label(RichText::new(text).color(DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(primary(l.t("Sí, quitar", "Yes, remove").into()))
                        .clicked()
                    {
                        self.ask(Act::Remove, &ctx);
                    }
                    if ui.button(l.t("No", "No")).clicked() {
                        self.confirm_remove = false;
                    }
                });
            });
            return;
        }
        let admin = |items: &[Item]| items.iter().any(|i| self.admin.contains(&i.id));
        if admin(&install) || admin(&remove) {
            ui.label(
                RichText::new(l.t(
                    "Windows pedirá permiso de administrador, porque parte de lo marcado se instaló con él.",
                    "Windows will ask for administrator permission, because some of these were installed with it.",
                ))
                .color(DIM)
                .size(13.5),
            );
        }
        ui.horizontal(|ui| {
            let missing: Vec<String> = self
                .rows()
                .filter(|(i, s)| self.places.can_install(i, s))
                .map(|(i, _)| i.id.clone())
                .collect();
            let all = !missing.is_empty() && missing.iter().all(|id| self.ticked.contains(id));
            let text = if all {
                l.t("Desmarcar todo", "Untick all")
            } else {
                l.t("Marcar lo que falta", "Tick what is missing")
            };
            if ui
                .add_enabled(!missing.is_empty(), Button::new(text))
                .clicked()
            {
                if all {
                    self.ticked.clear();
                } else {
                    self.ticked.extend(missing);
                }
            }
            if ops::backups_dir().is_dir()
                && ui.button(l.t("Ver respaldos", "See backups")).clicked()
            {
                win::open(ops::backups_dir());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let size: u64 = install.iter().map(Item::size).sum();
                let new = install.iter().any(|i| {
                    self.rows()
                        .any(|(r, s)| r.id == i.id && *s == State::Missing)
                });
                let verb = if new || install.is_empty() {
                    l.t("Instalar", "Install")
                } else {
                    l.t("Actualizar", "Update")
                };
                let text = match install.len() {
                    0 => verb.to_string(),
                    n => format!("{verb} {n} · {}", megabytes(size)),
                };
                if ui.add_enabled(!install.is_empty(), primary(text)).clicked() {
                    self.ask(Act::Install, &ctx);
                }
                let text = match remove.len() {
                    0 => l.t("Quitar", "Remove").to_string(),
                    n => format!("{} {n}", l.t("Quitar", "Remove")),
                };
                if ui
                    .add_enabled(!remove.is_empty(), Button::new(text))
                    .clicked()
                {
                    self.confirm_remove = true;
                }
            });
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let pad = Frame::new()
            .fill(BG)
            .inner_margin(Margin::symmetric(18, 14));
        egui::Panel::top("top")
            .frame(pad)
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("bottom")
            .frame(pad)
            .show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 0)))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(12.0);
                        if self.group == SHADERS {
                            self.shaders_card(ui);
                        }
                        self.list(ui);
                        ui.add_space(12.0);
                    });
            });
    }
}
