//! L'aspetto comune alle finestre: colori, caratteri e pezzi disegnati a mano.
//! L'interfaccia è tutta neutra, così l'unico colore forte è quello dei LED.
use crate::config::{Colore, Regola};
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};

pub const FONDO: Color32 = Color32::from_rgb(25, 26, 29);
pub const LATO: Color32 = Color32::from_rgb(14, 15, 17);
pub const SCHEDA: Color32 = Color32::from_rgb(34, 36, 40);
pub const SOPRA: Color32 = Color32::from_rgb(47, 50, 55);
pub const LINEA: Color32 = Color32::from_rgb(62, 66, 72);
pub const TESTO: Color32 = Color32::from_rgb(236, 237, 238);
pub const TENUE: Color32 = Color32::from_rgb(168, 173, 180);
/// Una luce che non dipende da noi: il colore vero non si può leggere.
pub const GRIGIO: Color32 = Color32::from_rgb(110, 116, 124);
pub const VERDE: Color32 = Color32::from_rgb(106, 208, 138);
pub const GIALLO: Color32 = Color32::from_rgb(235, 190, 90);
pub const ROSSO: Color32 = Color32::from_rgb(242, 116, 106);

pub fn titolo(testo: impl Into<String>, grande: f32) -> RichText {
    RichText::new(testo).font(FontId::new(grande, FontFamily::Name("titoli".into()))).color(TESTO)
}

pub fn forte(testo: impl Into<String>) -> RichText {
    RichText::new(testo).family(FontFamily::Name("forte".into())).color(TESTO)
}

pub fn tenue(testo: impl Into<String>) -> RichText {
    RichText::new(testo).size(14.0).color(TENUE)
}

pub fn icona() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icona.png")).unwrap_or_default()
}

pub fn applica(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    for (nome, dati) in [
        ("barlow", &include_bytes!("../assets/Barlow-Regular.ttf")[..]),
        ("barlow-medio", &include_bytes!("../assets/Barlow-Medium.ttf")[..]),
        ("barlow-forte", &include_bytes!("../assets/Barlow-SemiBold.ttf")[..]),
        ("barlow-titoli", &include_bytes!("../assets/BarlowCondensed-SemiBold.ttf")[..]),
    ] {
        f.font_data.insert(nome.into(), FontData::from_static(dati).into());
    }
    f.families.entry(FontFamily::Proportional).or_default().insert(0, "barlow".into());
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    let normali = f.families[&FontFamily::Proportional].clone();
    for (famiglia, primo) in [("medio", "barlow-medio"), ("forte", "barlow-forte"), ("titoli", "barlow-titoli")] {
        let mut elenco = normali.clone();
        elenco[0] = primo.into();
        f.families.insert(FontFamily::Name(famiglia.into()), elenco);
    }
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let medio = FontFamily::Name("medio".into());
        s.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(TextStyle::Button, FontId::new(15.0, medio));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Heading, FontId::new(23.0, FontFamily::Name("titoli".into())));
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_rail_height = 6.0;

        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (FONDO, SCHEDA, LATO, SCHEDA);
        v.hyperlink_color = TESTO;
        v.weak_text_color = Some(TENUE);
        v.selection.bg_fill = Color32::from_rgb(84, 90, 98);
        v.selection.stroke = Stroke::new(1.0, TESTO);
        v.slider_trailing_fill = true;
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        let w = &mut v.widgets;
        for (stato, fondo, linea) in [
            (&mut w.noninteractive, SCHEDA, LINEA),
            (&mut w.inactive, SOPRA, Color32::TRANSPARENT),
            (&mut w.hovered, LINEA, Color32::from_rgb(90, 96, 104)),
            (&mut w.active, Color32::from_rgb(66, 71, 78), TESTO),
            (&mut w.open, LINEA, LINEA),
        ] {
            (stato.bg_fill, stato.weak_bg_fill) = (fondo, fondo);
            stato.bg_stroke = Stroke::new(1.0, linea);
            stato.fg_stroke = Stroke::new(1.0, TESTO);
            stato.corner_radius = CornerRadius::same(8);
            stato.expansion = 0.0;
        }
    });
}

/// Come appare a schermo un colore dei LED.
pub fn schermo(c: Colore) -> Color32 {
    let v = |l: u8| [0, 105, 180, 255][l.min(3) as usize];
    if c == Colore(0, 0, 0) { Color32::from_rgb(10, 11, 12) } else { Color32::from_rgb(v(c.0), v(c.1), v(c.2)) }
}

pub fn scheda<R>(ui: &mut Ui, dentro: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(SCHEDA).corner_radius(12).inner_margin(20).show(ui, |ui| {
        ui.set_width(ui.available_width());
        dentro(ui)
    }).inner
}

/// Il bottone più importante della pagina.
pub fn principale(ui: &mut Ui, testo: impl Into<String>) -> Response {
    let testo = RichText::new(testo).color(Color32::from_rgb(20, 21, 23));
    ui.add(Button::new(testo).fill(TESTO).min_size(vec2(0.0, 36.0)))
}

/// Il contorno di quello che è scelto con la tastiera.
pub fn fuoco(ui: &Ui, r: &Response, area: Rect, raggio: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(area, raggio, Stroke::new(2.0, TESTO), StrokeKind::Outside);
    }
}

pub fn interruttore(ui: &mut Ui, acceso: &mut bool) -> Response {
    let (area, mut r) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if r.clicked() {
        *acceso = !*acceso;
        r.mark_changed();
    }
    // Bianco e non verde: i colori forti sono solo quelli delle luci.
    let quanto = ui.ctx().animate_bool_responsive(r.id, *acceso);
    let bordo = if r.hovered() { TESTO } else { GRIGIO };
    ui.painter().rect(area, 11.0, SOPRA.lerp_to_gamma(TESTO, quanto), Stroke::new(1.0, bordo), StrokeKind::Inside);
    let x = egui::lerp(area.left() + 11.0..=area.right() - 11.0, quanto);
    ui.painter().circle_filled(pos2(x, area.center().y), 7.0, TENUE.lerp_to_gamma(LATO, quanto));
    fuoco(ui, &r, area, 11.0);
    let stato = *acceso;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, stato, ""));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Una scelta fra poche voci, tutte in vista.
pub fn segmenti<T: PartialEq + Copy>(ui: &mut Ui, scelta: &mut T, voci: &[(T, &str)]) {
    let larga = ui.available_width();
    let (area, _) = ui.allocate_exact_size(vec2(larga, 34.0), Sense::hover());
    ui.painter().rect_filled(area, 9.0, LATO);
    let passo = larga / voci.len() as f32;
    for (i, (v, nome)) in voci.iter().enumerate() {
        let r = Rect::from_min_size(area.min + vec2(passo * i as f32, 0.0), vec2(passo, 34.0)).shrink(3.0);
        let risposta = ui.interact(r, ui.scope_id().with(("segmento", nome)), Sense::click());
        if risposta.clicked() {
            *scelta = *v;
        }
        let questo = *scelta == *v;
        if questo || risposta.hovered() {
            ui.painter().rect_filled(r, 7.0, if questo { LINEA } else { SCHEDA });
        }
        fuoco(ui, &risposta, r, 7.0);
        risposta.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, questo, *nome));
        let colore = if questo { TESTO } else { TENUE };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, nome, TextStyle::Button.resolve(ui.style()), colore);
    }
}

pub fn campione(p: &Painter, area: Rect, colore: Color32) {
    strisce(p, area, &[colore]);
}

/// Il campione di una regola: se lampeggia si vedono tutti i suoi colori.
pub fn campione_regola(p: &Painter, area: Rect, r: &Regola) {
    strisce(p, area, &r.colori().into_iter().map(schermo).collect::<Vec<_>>());
}

fn strisce(p: &Painter, area: Rect, colori: &[Color32]) {
    let raggio = (area.height() / 4.0).min(8.0);
    for (i, c) in colori.iter().enumerate() {
        // Ognuna arriva fino in fondo e la successiva la copre: così a destra gli angoli restano tondi.
        let x = area.left() + area.width() * i as f32 / colori.len() as f32;
        let r = raggio as u8;
        let angoli = if i == 0 { CornerRadius::same(r) } else { CornerRadius { nw: 0, sw: 0, ne: r, se: r } };
        p.rect_filled(area.with_min_x(x), angoli, *c);
    }
    p.rect_stroke(area, raggio, Stroke::new(1.0, Color32::from_white_alpha(45)), StrokeKind::Inside);
}

/// Una luce sfumata: piena al centro, niente al bordo.
pub fn bagliore(p: &Painter, centro: Pos2, raggio: f32, colore: Color32, forza: f32) {
    const LATI: u32 = 40;
    let mut m = Mesh::default();
    m.colored_vertex(centro, colore.gamma_multiply(forza));
    for (quanto, luce) in [(0.35, 0.45), (0.7, 0.12), (1.0, 0.0)] {
        for i in 0..LATI {
            let a = i as f32 / LATI as f32 * std::f32::consts::TAU;
            m.colored_vertex(centro + Vec2::angled(a) * raggio * quanto, colore.gamma_multiply(forza * luce));
        }
    }
    for i in 0..LATI {
        let j = (i + 1) % LATI;
        m.add_triangle(0, 1 + i, 1 + j);
        for anello in 0..2 {
            let (dentro, fuori) = (1 + anello * LATI, 1 + (anello + 1) * LATI);
            m.add_triangle(dentro + i, fuori + i, fuori + j);
            m.add_triangle(dentro + i, fuori + j, dentro + j);
        }
    }
    p.add(Shape::mesh(m));
}
