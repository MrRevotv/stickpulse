//! I pezzi che si ripetono nelle pagine.
use crate::{
    config::{Colore, SPENTO},
    stile::*,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, CursorIcon, FontId, Layout, Painter, Pos2, Rect, Response, ScrollArea, Sense, Slider, Stroke,
    StrokeKind, TextStyle, Ui, UiBuilder, Vec2, pos2, text::LayoutJob, vec2,
};
use egui_phosphor::regular as segni;

/// Oltre questa larghezza le righe diventano scomode da leggere.
pub const LARGA: f32 = 1120.0;
/// Il posto della barra di scorrimento.
const BARRA: f32 = 12.0;

/// La colonna centrale della pagina, dentro lo spazio che c'è.
pub fn colonna(spazio: Rect) -> Rect {
    let largo = (spazio.width() - BARRA).min(LARGA);
    let sinistra = spazio.left() + (spazio.width() - BARRA - largo) / 2.0;
    Rect::from_min_size(pos2(sinistra.round(), spazio.top()), vec2(largo.floor(), spazio.height()))
}

/// Una pagina che scorre, con il contenuto in colonna.
pub fn pagina(ui: &mut Ui, id: &str, dentro: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        let area = colonna(ui.available_rect_before_wrap());
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            dentro(ui);
            ui.add_space(12.0);
        });
    });
}

/// Una riga di testo che non esce da `largo`: se non ci sta finisce con i puntini.
pub fn testo_corto(p: &Painter, sinistra: Pos2, largo: f32, testo: &str, carattere: FontId, colore: Color32) -> Rect {
    let mut riga = LayoutJob::simple_singleline(testo.into(), carattere, colore);
    riga.wrap = egui::text::TextWrapping::truncate_at_width(largo.max(0.0));
    let g = p.layout_job(riga);
    let area = Align2::LEFT_CENTER.anchor_size(sinistra, g.size());
    p.galley(area.min, g, colore);
    area
}

/// Due riquadri affiancati, larghi uguali.
pub fn due_colonne(ui: &mut Ui, dentro: impl FnOnce(&mut Ui, &mut Ui)) {
    const TRA: f32 = 12.0;
    let spazio = ui.available_rect_before_wrap();
    let largo = (spazio.width() - TRA) / 2.0;
    let mut meta = |i: f32, id| {
        let area = Rect::from_min_size(spazio.min + vec2((largo + TRA) * i, 0.0), vec2(largo, spazio.height()));
        ui.new_child(UiBuilder::new().id_salt(id).max_rect(area).layout(Layout::top_down(Align::LEFT)))
    };
    let (mut a, mut b) = (meta(0.0, "prima"), meta(1.0, "seconda"));
    dentro(&mut a, &mut b);
    ui.allocate_rect(a.min_rect().union(b.min_rect()), Sense::hover());
}

/// Quello che dipende dalla voce sopra, un po' più a destra.
pub fn rientro(ui: &mut Ui, dentro: impl FnOnce(&mut Ui)) {
    let spazio = ui.available_rect_before_wrap();
    ui.scope_builder(UiBuilder::new().max_rect(spazio.with_min_x(spazio.left() + 24.0)), dentro);
}

/// Un pallino di stato e il suo testo.
pub fn stato(ui: &mut Ui, colore: Color32, testo: &str) {
    ui.horizontal_top(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
        ui.painter().circle_filled(area.center(), 4.0, colore);
        ui.vertical(|ui| ui.label(testo));
    });
}

/// Una riga con il testo a sinistra e un interruttore a destra.
pub fn opzione(ui: &mut Ui, acceso: &mut bool, nome: impl Into<egui::WidgetText>, spiega: &str) -> bool {
    let mut cambiato = false;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(ui.available_width() - 60.0, 0.0), Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(nome);
            if !spiega.is_empty() {
                ui.label(tenue(spiega));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| cambiato = interruttore(ui, acceso).changed());
    });
    cambiato
}

/// Una parte che di solito non serve: si apre premendo il titolo, e resta aperta finché dura la finestra.
pub fn altro(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, titolo: &str, dentro: impl FnOnce(&mut Ui)) {
    let id = ui.scope_id().with(id);
    let mut aperto = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let prima = aperto;
    pieghevole(ui, &mut aperto, titolo, dentro);
    if aperto != prima {
        ui.data_mut(|d| d.insert_temp(id, aperto));
    }
}

/// Lo stesso, per chi si ricorda da sé se è aperta.
pub fn pieghevole(ui: &mut Ui, aperto: &mut bool, titolo: &str, dentro: impl FnOnce(&mut Ui)) {
    let segno = if *aperto { segni::CARET_DOWN } else { segni::CARET_RIGHT };
    let bottone = Button::new(tenue(format!("{segno}  {titolo}"))).frame(false);
    if ui.add(bottone).on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *aperto = !*aperto;
    }
    if *aperto {
        dentro(ui);
    }
}

/// Un cursore con la virgola al posto del punto.
pub fn con_virgola(s: Slider) -> Slider {
    s.custom_formatter(|n, _| format!("{n:.1}").replace('.', ",")).custom_parser(|t| t.trim().replace(',', ".").parse().ok())
}

/// Una riga premibile alta `alta`, con il fondo che risponde al mouse e alla tastiera.
pub fn riga(ui: &mut Ui, alta: f32, nome: &str) -> (Rect, Response) {
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), alta), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(area.expand2(vec2(8.0, 0.0)), 8.0, SOPRA);
    }
    fuoco(ui, &r, area.expand2(vec2(8.0, 0.0)), 8.0);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nome));
    (area, r.on_hover_cursor(CursorIcon::PointingHand))
}

/// Un quadratino da scegliere: chiaro se è usato, con sotto il suo colore se ne ha uno.
pub fn casella(ui: &mut Ui, nome: &str, usata: bool, scelta: bool, colore: Option<Color32>) -> Response {
    let carattere = TextStyle::Button.resolve(ui.style());
    let largo = ui.painter().layout_no_wrap(nome.into(), carattere.clone(), TESTO).size().x + 20.0;
    let (area, r) = ui.allocate_exact_size(vec2(largo.max(40.0), 34.0), Sense::click());
    let pieno = usata && colore.is_none();
    let fondo = match (pieno, r.hovered()) {
        (true, false) => TESTO,
        (true, true) => Color32::WHITE,
        (_, true) => LINEA,
        _ => SOPRA,
    };
    ui.painter().rect_filled(area, 8.0, fondo);
    if let Some(c) = colore {
        ui.painter().rect_filled(Rect::from_center_size(area.center_bottom() - vec2(0.0, 6.0), vec2(area.width() - 16.0, 4.0)), 2.0, c);
    }
    let centro = area.center() - vec2(0.0, if colore.is_some() { 3.0 } else { 0.0 });
    ui.painter().text(centro, Align2::CENTER_CENTER, nome, carattere, if pieno { LATO } else { TESTO });
    if scelta || r.has_focus() {
        ui.painter().rect_stroke(area, 8.0, Stroke::new(2.0, if pieno { GRIGIO } else { TESTO }), StrokeKind::Outside);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, usata, nome));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Non è un colore vero: nella tavolozza nessuno risulta scelto.
pub const NESSUNO: Colore = Colore(9, 9, 9);

pub const PRONTI: [(Colore, &str); 16] = [
    (Colore(3, 0, 0), "Rosso"),
    (Colore(3, 1, 0), "Arancio"),
    (Colore(3, 2, 0), "Ambra"),
    (Colore(3, 3, 0), "Giallo"),
    (Colore(2, 3, 0), "Lime"),
    (Colore(0, 3, 0), "Verde"),
    (Colore(0, 3, 1), "Menta"),
    (Colore(0, 3, 3), "Ciano"),
    (Colore(0, 1, 3), "Azzurro"),
    (Colore(0, 0, 3), "Blu"),
    (Colore(1, 0, 3), "Indaco"),
    (Colore(2, 0, 3), "Viola"),
    (Colore(3, 0, 3), "Magenta"),
    (Colore(3, 0, 1), "Rosa"),
    (Colore(3, 3, 3), "Bianco"),
    (SPENTO, "Spento"),
];

/// I colori pronti e, per chi li vuole, i quattro livelli veri di ogni canale.
pub fn scegli_colore(ui: &mut Ui, id: &str, c: &mut Colore) {
    ui.push_id(id, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        let lato = ((ui.available_width() - 7.0 * 8.0) / 8.0).min(40.0);
        for fila in PRONTI.chunks(8) {
            ui.horizontal(|ui| {
                for (questo, nome) in fila {
                    let (area, r) = ui.allocate_exact_size(vec2(lato, 30.0), Sense::click());
                    ui.painter().rect_filled(area, 7.0, schermo(*questo));
                    if *questo == SPENTO {
                        ui.painter().text(area.center(), Align2::CENTER_CENTER, segni::PROHIBIT, FontId::proportional(16.0), TENUE);
                    }
                    let bordo = match (questo == c, r.hovered() || r.has_focus()) {
                        (true, _) => Stroke::new(2.0, TESTO),
                        (_, true) => Stroke::new(1.0, TESTO),
                        _ => Stroke::new(1.0, Color32::from_white_alpha(30)),
                    };
                    let bordato = if questo == c { area.expand(2.0) } else { area };
                    ui.painter().rect_stroke(bordato, 8.0, bordo, StrokeKind::Outside);
                    if r.clicked() {
                        *c = *questo;
                    }
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, questo == c, *nome));
                    r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(*nome);
                }
            });
        }
        if *c != NESSUNO && !PRONTI.iter().any(|p| p.0 == *c) {
            ui.horizontal(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(lato, 20.0), Sense::hover());
                campione(ui.painter(), area, schermo(*c), None);
                ui.label(tenue("Colore scelto"));
            });
        }
        altro(ui, "canali", "Altri colori", |ui| canali(ui, c));
    });
}

fn canali(ui: &mut Ui, c: &mut Colore) {
    for (nome, i) in [("Rosso", 0), ("Verde", 1), ("Blu", 2)] {
        ui.horizontal(|ui| {
            let (area, _) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::hover());
            ui.painter().text(area.left_center(), Align2::LEFT_CENTER, nome, TextStyle::Small.resolve(ui.style()), TENUE);
            ui.spacing_mut().item_spacing.x = 4.0;
            let largo = ((ui.available_width() - 3.0 * 4.0) / 4.0).min(80.0);
            for livello in 0..4u8 {
                let (area, r) = ui.allocate_exact_size(vec2(largo, 24.0), Sense::click());
                let canale = match i {
                    0 => &mut c.0,
                    1 => &mut c.1,
                    _ => &mut c.2,
                };
                if r.clicked() {
                    *canale = livello;
                }
                let mut solo = [0; 3];
                solo[i] = livello;
                let pieno = livello <= *canale && livello > 0;
                ui.painter().rect_filled(area, 5.0, if pieno { schermo(Colore(solo[0], solo[1], solo[2])) } else { LATO });
                let bordo = if r.hovered() || r.has_focus() || livello == *canale { TESTO } else { LINEA };
                ui.painter().rect_stroke(area, 5.0, Stroke::new(1.0, bordo), StrokeKind::Inside);
                r.on_hover_text(["spento", "30%", "60%", "100%"][livello as usize]);
            }
        });
    }
}
