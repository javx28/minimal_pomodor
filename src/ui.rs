//! Ventana, dibujo Cairo, controles de teclado y edición de preferencias.

use crate::{
    config::{Config, BREAK_MAX, DEFAULT_COLOR, MAX_OPACITY, MIN_OPACITY, STUDY_MAX},
    timer::{Mode, Timer},
};
use gtk4::{self as gtk, cairo, gdk, glib, prelude::*};
use std::{
    cell::RefCell,
    f64::consts::{FRAC_PI_2, TAU},
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

type Shared = Rc<RefCell<State>>;
const PALETTE: [(&str, &str, &str); 7] = [
    ("Amarillo", "yellow", DEFAULT_COLOR),
    ("Morado", "purple", "#BD9DF5"),
    ("Verde", "green", "#85D9A2"),
    ("Cian", "cyan", "#74DAE4"),
    ("Naranja", "orange", "#FFAB71"),
    ("Rojo", "red", "#FF858C"),
    ("Blanco", "white", "#F4F4F6"),
];

struct State {
    config: Config,
    timer: Timer,
    color: gdk::RGBA,
}

impl State {
    fn duration(&self, mode: Mode) -> Duration {
        let minutes = match mode {
            Mode::Study => self.config.study_minutes,
            Mode::Break => self.config.break_minutes,
        };
        Duration::from_secs(u64::from(minutes) * 60)
    }

    /// Notifica el cambio de fase una vez, incluso si la ventana quedó inactiva.
    fn advance(&mut self, now: Instant) {
        let next = self.timer.mode().other();
        let duration = self.duration(next);
        if let Some(finished) = self.timer.advance(now, duration, self.config.auto_start) {
            announce(finished, self.config.sound);
        }
    }

    fn act(&mut self, action: Action) {
        let now = Instant::now();
        let previous = self.timer.mode();
        self.advance(now);
        // Una pulsación en el límite no modifica la fase que acaba de abrirse.
        if previous != self.timer.mode() {
            return;
        }
        match action {
            Action::Toggle => self.timer.toggle(now),
            Action::Reset => self.timer.select(previous, self.duration(previous)),
            Action::Switch => {
                let next = previous.other();
                self.timer.select(next, self.duration(next));
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Reset,
    Switch,
}

pub fn build(app: &gtk::Application) {
    let config = Config::load();
    let color = gdk::RGBA::parse(&config.color).expect("color HEX validado");
    let timer = Timer::new(Duration::from_secs(u64::from(config.study_minutes) * 60));
    let state = Rc::new(RefCell::new(State { config, timer, color }));

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Minimal Pomodoro")
        .decorated(false)
        .resizable(false)
        .default_width(240)
        .default_height(260)
        .build();
    window.add_css_class("pomodoro");

    let panel = gtk::Overlay::new();
    panel.add_css_class("panel");
    window.set_child(Some(&panel));

    let background = gtk::CssProvider::new();
    #[allow(deprecated)]
    panel.style_context().add_provider(&background, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    apply_opacity(&background, state.borrow().config.opacity);

    let ring = gtk::DrawingArea::new();
    ring.set_focusable(true);
    panel.set_child(Some(&ring));
    ring.set_draw_func({
        let state = state.clone();
        move |_, cr, width, height| {
            let state = state.borrow();
            draw_ring(cr, width, height, state.timer.fraction(Instant::now()), state.color);
        }
    });

    let readout = gtk::Box::new(gtk::Orientation::Vertical, 3);
    readout.set_halign(gtk::Align::Center);
    readout.set_valign(gtk::Align::Center);
    readout.set_margin_bottom(30);
    readout.set_can_target(false);
    let time = gtk::Label::new(None);
    time.add_css_class("time");
    time.set_can_target(false);
    let mode = gtk::Label::new(None);
    mode.add_css_class("mode");
    mode.set_can_target(false);
    readout.append(&time);
    readout.append(&mode);
    panel.add_overlay(&readout);

    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    controls.add_css_class("controls");
    controls.set_halign(gtk::Align::Center);
    controls.set_valign(gtk::Align::End);
    controls.set_margin_bottom(12);
    let play = action_button(&state, "media-playback-start-symbolic", "Iniciar (Espacio)", Action::Toggle);
    let reset = action_button(&state, "view-refresh-symbolic", "Reiniciar (R)", Action::Reset);
    let switch = action_button(&state, "object-flip-horizontal-symbolic", "Cambiar fase (S)", Action::Switch);
    let settings = gtk::MenuButton::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Ajustes (F2)")
        .build();
    settings.set_focus_on_click(false);
    let popover = settings_popover(&state, &ring, &background);
    settings.set_popover(Some(&popover));
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_tooltip_text(Some("Cerrar (Esc)"));
    close.set_focus_on_click(false);
    close.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(window) = window.upgrade() {
                window.close();
            }
        }
    });

    controls.append(&play);
    controls.append(&reset);
    controls.append(&switch);
    controls.append(&settings);
    controls.append(&close);
    panel.add_overlay(&controls);

    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter({
        let controls = controls.clone();
        move |_, _, _| controls.add_css_class("hover")
    });
    motion.connect_leave({
        let controls = controls.clone();
        move |_| controls.remove_css_class("hover")
    });
    panel.add_controller(motion);
    popover.connect_visible_notify({
        let controls = controls.downgrade();
        move |popover| {
            if let Some(controls) = controls.upgrade() {
                if popover.is_visible() {
                    controls.add_css_class("menu-open");
                } else {
                    controls.remove_css_class("menu-open");
                }
            }
        }
    });
    enable_drag(&ring, &window);
    enable_keys(&window, &settings, &popover, &state);

    update_readout(&state.borrow().timer, &time, &mode, &play, Instant::now());
    // Las referencias débiles permiten destruir la ventana y retirar la fuente.
    let weak_widgets = (ring.downgrade(), time.downgrade(), mode.downgrade(), play.downgrade());
    let mut last_fraction = 1.0;
    glib::timeout_add_local(Duration::from_millis(32), move || {
        let (Some(ring), Some(time), Some(mode), Some(play)) = (
            weak_widgets.0.upgrade(), weak_widgets.1.upgrade(),
            weak_widgets.2.upgrade(), weak_widgets.3.upgrade(),
        ) else {
            return glib::ControlFlow::Break;
        };
        let now = Instant::now();
        let mut state = state.borrow_mut();
        state.advance(now);
        update_readout(&state.timer, &time, &mode, &play, now);
        let fraction = state.timer.fraction(now);
        if fraction != last_fraction {
            ring.queue_draw();
            last_fraction = fraction;
        }
        glib::ControlFlow::Continue
    });
    gtk::prelude::GtkWindowExt::set_focus(&window, Some(&ring));
    window.present();
}

fn action_button(state: &Shared, icon: &str, label: &str, action: Action) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(label));
    button.set_focus_on_click(false);
    button.connect_clicked({
        let state = state.clone();
        move |_| state.borrow_mut().act(action)
    });
    button
}

/// Usa las coordenadas de superficie y el dispositivo del evento real de GDK.
fn enable_drag(ring: &gtk::DrawingArea, window: &gtk::ApplicationWindow) {
    let drag = gtk::GestureClick::new();
    drag.set_button(1);
    let window = window.downgrade();
    drag.connect_pressed(move |gesture, _, _, _| {
        let Some(surface) = window.upgrade().and_then(|window| window.surface()) else {
            return;
        };
        let Ok(toplevel) = surface.dynamic_cast::<gdk::Toplevel>() else {
            return;
        };
        let Some(event) = gesture.current_event() else {
            return;
        };
        if let (Some(device), Some((x, y))) = (event.device(), event.position()) {
            toplevel.begin_move(&device, 1, x, y, event.time());
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    ring.add_controller(drag);
}

/// Los atajos globales ceden el teclado a los campos del popover.
fn enable_keys(
    window: &gtk::ApplicationWindow,
    settings: &gtk::MenuButton,
    popover: &gtk::Popover,
    state: &Shared,
) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (weak_window, settings, popover, state) =
        (window.downgrade(), settings.downgrade(), popover.downgrade(), state.clone());
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        use glib::Propagation::{Proceed, Stop};
        if popover.upgrade().is_some_and(|popover| popover.is_visible())
            || modifiers.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK)
        {
            return Proceed;
        }
        match key {
            gdk::Key::space => state.borrow_mut().act(Action::Toggle),
            gdk::Key::r | gdk::Key::R => state.borrow_mut().act(Action::Reset),
            gdk::Key::s | gdk::Key::S => state.borrow_mut().act(Action::Switch),
            gdk::Key::F2 => {
                if let Some(settings) = settings.upgrade() {
                    settings.popup();
                }
            }
            gdk::Key::Escape => {
                if let Some(window) = weak_window.upgrade() {
                    window.close();
                }
            }
            _ => return Proceed,
        }
        Stop
    });
    window.add_controller(keys);
}

fn update_readout(timer: &Timer, time: &gtk::Label, mode: &gtk::Label, play: &gtk::Button, now: Instant) {
    let remaining = timer.remaining(now);
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    let text = format!("{:02}:{:02}", seconds / 60, seconds % 60);
    if time.text().as_str() != text {
        time.set_text(&text);
    }
    if mode.text().as_str() != timer.mode().label() {
        mode.set_text(timer.mode().label());
    }

    let (icon, tooltip) = if timer.running() {
        ("media-playback-pause-symbolic", "Pausar (Espacio)")
    } else {
        ("media-playback-start-symbolic", "Iniciar (Espacio)")
    };
    if play.icon_name().as_deref() != Some(icon) {
        play.set_icon_name(icon);
        play.set_tooltip_text(Some(tooltip));
    }
}

/// Dibuja la pista y el tramo restante con extremos redondeados.
fn draw_ring(cr: &cairo::Context, width: i32, height: i32, fraction: f64, color: gdk::RGBA) {
    let x = f64::from(width) / 2.0;
    let y = (f64::from(height) - 30.0) / 2.0;
    let radius = 81.0;
    cr.set_antialias(cairo::Antialias::Best);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_width(4.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
    cr.arc(x, y, radius, 0.0, TAU);
    let _ = cr.stroke();
    if fraction > 0.0 {
        cr.set_source_rgb(color.red().into(), color.green().into(), color.blue().into());
        cr.arc(x, y, radius, -FRAC_PI_2, -FRAC_PI_2 + TAU * fraction);
        let _ = cr.stroke();
    }
}

fn apply_opacity(css: &gtk::CssProvider, opacity: f64) {
    css.load_from_data(&format!(".panel {{ background-color: rgba(18, 18, 22, {opacity:.2}); }}"));
}

fn settings_popover(state: &Shared, ring: &gtk::DrawingArea, background: &gtk::CssProvider) -> gtk::Popover {
    let popover = gtk::Popover::new();
    popover.add_css_class("settings");
    popover.set_position(gtk::PositionType::Top);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let heading = gtk::Label::new(Some("Color del anillo"));
    heading.set_xalign(0.0);
    heading.add_css_class("heading");
    body.append(&heading);

    let palette = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let dialog = gtk::ColorDialog::builder().title("Color del anillo").with_alpha(false).build();
    let custom = gtk::ColorDialogButton::new(Some(dialog));
    custom.set_rgba(&state.borrow().color);
    custom.set_tooltip_text(Some("Elegir color personalizado"));
    custom.connect_rgba_notify({
        let (state, ring) = (state.clone(), ring.downgrade());
        move |button| {
            let color = button.rgba();
            let channel = |value: f32| (value * 255.0).round() as u8;
            let mut state = state.borrow_mut();
            state.config.color = format!("#{:02X}{:02X}{:02X}", channel(color.red()), channel(color.green()), channel(color.blue()));
            state.color = color;
            state.config.persist();
            if let Some(ring) = ring.upgrade() {
                ring.queue_draw();
            }
        }
    });
    for (label, class, hex) in PALETTE {
        let swatch = gtk::Button::new();
        swatch.add_css_class("swatch");
        swatch.add_css_class(class);
        swatch.set_tooltip_text(Some(label));
        let color = gdk::RGBA::parse(hex).expect("color de la paleta válido");
        let custom = custom.clone();
        swatch.connect_clicked(move |_| custom.set_rgba(&color));
        palette.append(&swatch);
    }
    body.append(&palette);
    body.append(&row("Color personalizado", &custom));
    body.append(&duration_row(state, ring, Mode::Study, "Estudio (min)", STUDY_MAX));
    body.append(&duration_row(state, ring, Mode::Break, "Descanso (min)", BREAK_MAX));

    let opacity = gtk::Scale::with_range(gtk::Orientation::Horizontal, MIN_OPACITY, MAX_OPACITY, 0.01);
    opacity.set_width_request(104);
    opacity.set_value(state.borrow().config.opacity);
    opacity.set_draw_value(false);
    opacity.connect_value_changed({
        let (state, background) = (state.clone(), background.clone());
        move |slider| {
            let mut state = state.borrow_mut();
            state.config.opacity = slider.value();
            apply_opacity(&background, state.config.opacity);
            state.config.persist();
        }
    });
    body.append(&row("Opacidad", &opacity));

    let auto = gtk::CheckButton::with_label("Iniciar siguiente fase");
    auto.set_active(state.borrow().config.auto_start);
    auto.connect_toggled({
        let state = state.clone();
        move |check| {
            let mut state = state.borrow_mut();
            state.config.auto_start = check.is_active();
            state.config.persist();
        }
    });
    let sound = gtk::CheckButton::with_label("Sonido al terminar");
    sound.set_active(state.borrow().config.sound);
    sound.connect_toggled({
        let state = state.clone();
        move |check| {
            let mut state = state.borrow_mut();
            state.config.sound = check.is_active();
            state.config.persist();
        }
    });
    body.append(&auto);
    body.append(&sound);
    popover.set_child(Some(&body));
    popover
}

fn row(label: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let label = gtk::Label::new(Some(label));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_mnemonic_widget(Some(control));
    row.append(&label);
    row.append(control);
    row
}

/// Una fase nueva refleja el ajuste al instante. Una fase empezada conserva su plazo.
fn duration_row(
    state: &Shared,
    ring: &gtk::DrawingArea,
    mode: Mode,
    label: &str,
    max: u32,
) -> gtk::Box {
    let spin = gtk::SpinButton::with_range(1.0, f64::from(max), 1.0);
    spin.set_numeric(true);
    spin.set_value(state.borrow().duration(mode).as_secs_f64() / 60.0);
    spin.connect_value_changed({
        let (state, ring) = (state.clone(), ring.downgrade());
        move |spin| {
            let mut state = state.borrow_mut();
            let minutes = spin.value_as_int() as u32;
            match mode {
                Mode::Study => state.config.study_minutes = minutes,
                Mode::Break => state.config.break_minutes = minutes,
            }
            if state.timer.mode() == mode && state.timer.untouched() {
                state.timer.select(mode, Duration::from_secs(u64::from(minutes) * 60));
                if let Some(ring) = ring.upgrade() {
                    ring.queue_draw();
                }
            }
            state.config.persist();
        }
    });
    row(label, &spin)
}

/// El servicio D-Bus y el reproductor corren fuera del hilo de GTK.
fn announce(finished: Mode, sound: bool) {
    if sound {
        std::thread::spawn(|| {
            if let Err(error) = Command::new("canberra-gtk-play").args(["--id", "complete"]).status() {
                eprintln!("No se pudo reproducir el sonido: {error}");
            }
        });
    }
    std::thread::spawn(move || {
        let summary = match finished {
            Mode::Study => "Estudio terminado",
            Mode::Break => "Descanso terminado",
        };
        if let Err(error) = notify_rust::Notification::new()
            .appname("Minimal Pomodoro")
            .summary(summary)
            .body(&format!("Siguiente fase: {}", finished.other().label()))
            .icon("appointment-soon")
            .show()
        {
            eprintln!("No se pudo mostrar la notificación: {error}");
        }
    });
}
