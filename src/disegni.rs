//! Le illustrazioni dei dispositivi, disegnate a mano con la luce del colore di adesso.
//! Ogni pezzo è una maglia di triangoli sfumata: i vertici vicini a un LED prendono un po' della sua luce.
use crate::stile;
use eframe::egui::{Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disegno {
    /// VIRPIL o Ursa Minor, impugnatura destra o sinistra.
    Virpil { destro: bool },
    Ursa { destro: bool },
    Vkb { destro: bool },
    Pannello,
    SwitchPanel,
    MultiPanel,
    Strip,
}

const NERO: Color32 = Color32::from_rgb(17, 18, 20);
const SCURO: Color32 = Color32::from_rgb(46, 49, 54);
const CORPO: Color32 = Color32::from_rgb(66, 70, 77);
const CHIARO: Color32 = Color32::from_rgb(92, 97, 105);
const METALLO: Color32 = Color32::from_rgb(150, 155, 163);
const RAME: Color32 = Color32::from_rgb(196, 136, 84);
/// Un LED spento.
const SPENTO: Color32 = Color32::from_rgb(74, 78, 84);

/// Un punto del disegno: x da -50 a 50 col centro in mezzo, y da 0 (in alto) a 100.
type Punto = (f32, f32);

/// Come prende la luce un pezzo.
#[derive(Clone, Copy, PartialEq)]
enum Ombra {
    Piatto,
    /// Un cilindro in piedi.
    Tondo,
    /// Una superficie illuminata dall'alto.
    Piano,
    /// È lui che fa luce: resta del suo colore.
    Led,
}

impl Ombra {
    /// Quanto è chiaro un punto, da sinistra a destra e dall'alto in basso (da 0 a 1).
    fn tono(self, u: f32, v: f32) -> f32 {
        match self {
            Tondo => 0.78 + 0.5 * (1.0 - ((u - 0.34) / 0.5).powi(2)).max(0.0),
            Piano => 1.18 - 0.34 * v,
            Piatto | Led => 1.0,
        }
    }
}

use Ombra::*;

/// Disegna il dispositivo centrato in `area`, in scala. `acceso` falso = i LED non danno luce propria.
pub fn dispositivo(p: &Painter, area: Rect, quale: Disegno, luce: Color32, acceso: bool) {
    let lato = area.width().min(area.height());
    if lato < 4.0 || !area.is_finite() {
        return;
    }
    let mut t = Tela {
        p,
        alto: area.center() - vec2(0.0, lato / 2.0),
        scala: lato / 100.0,
        verso: 1.0,
        luce: acceso.then_some(luce),
        luci: vec![],
    };
    match quale {
        Disegno::Virpil { destro } => t.girata(destro).virpil(),
        Disegno::Ursa { destro } => t.girata(destro).ursa(),
        Disegno::Vkb { destro } => t.girata(destro).vkb(),
        Disegno::Pannello => t.pannello(),
        Disegno::SwitchPanel => t.switch_panel(),
        Disegno::MultiPanel => t.multi_panel(),
        Disegno::Strip => t.strip(),
    }
}

/// Un LED che illumina quello che ha intorno.
struct Lume {
    dove: Punto,
    raggio: f32,
    forza: f32,
}

struct Tela<'a> {
    p: &'a Painter,
    alto: Pos2,
    scala: f32,
    /// -1 per i joystick sinistri, disegnati allo specchio.
    verso: f32,
    luce: Option<Color32>,
    luci: Vec<Lume>,
}

/// I pezzi con cui sono fatti tutti i disegni.
impl Tela<'_> {
    fn girata(&mut self, destro: bool) -> &mut Self {
        self.verso = if destro { 1.0 } else { -1.0 };
        self
    }

    /// Nelle icone i particolari minuti diventano rumore.
    fn dettagli(&self) -> bool {
        self.scala > 0.75
    }

    fn q(&self, (x, y): Punto) -> Pos2 {
        self.alto + vec2(x * self.verso, y) * self.scala
    }

    /// Mette i LED del disegno: l'alone dietro, e la luce che i pezzi disegnati dopo riceveranno.
    fn illumina(&mut self, luci: Vec<Lume>) {
        for l in &luci {
            self.alone(l.dove, l.raggio * 0.95, 0.3 * l.forza);
        }
        self.luci = luci;
    }

    /// Luce che si somma a quello che c'è sotto.
    fn alone(&self, dove: Punto, raggio: f32, forza: f32) {
        if let Some(c) = self.luce {
            stile::bagliore(self.p, self.q(dove), raggio * self.scala, somma(c), forza);
        }
    }

    fn tinta(&self, base: Color32, (x, y): Punto) -> Color32 {
        let Some(luce) = self.luce else { return base };
        let quanta: f32 = self.luci.iter().map(|l| {
            let d = (x - l.dove.0).hypot(y - l.dove.1) / l.raggio;
            l.forza * (1.0 - d.min(1.0)).powi(2)
        }).sum();
        base + somma(luce).gamma_multiply(quanta.min(0.75))
    }

    /// Riempie lo spazio tra due bordi, dati come coppie (sinistra, destra) dall'alto in basso.
    /// Va bene anche per le forme concave, e il contorno sfuma in un pixel.
    fn sagoma(&self, sezioni: &[(Punto, Punto)], base: Color32, ombra: Ombra) {
        const COLONNE: usize = 8;
        let righe = sezioni.len();
        if righe < 2 {
            return;
        }
        let mut m = Mesh::default();
        let mut punti = Vec::with_capacity(righe * (COLONNE + 1));
        for (i, (a, b)) in sezioni.iter().enumerate() {
            for j in 0..=COLONNE {
                let u = j as f32 / COLONNE as f32;
                let punto = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
                // La luce della stanza viene sempre da sinistra, anche nei disegni allo specchio.
                let u = if self.verso < 0.0 { 1.0 - u } else { u };
                let colore = scala_tono(base, ombra.tono(u, i as f32 / (righe - 1) as f32));
                let colore = if ombra == Led { colore } else { self.tinta(colore, punto) };
                punti.push(self.q(punto));
                m.colored_vertex(punti[punti.len() - 1], colore);
            }
        }
        let n = |i: usize, j: usize| (i * (COLONNE + 1) + j) as u32;
        for i in 0..righe - 1 {
            for j in 0..COLONNE {
                m.add_triangle(n(i, j), n(i, j + 1), n(i + 1, j + 1));
                m.add_triangle(n(i, j), n(i + 1, j + 1), n(i + 1, j));
            }
        }

        // Il contorno: giù a destra, indietro sul fondo, su a sinistra.
        let mut giro: Vec<u32> = (0..COLONNE).map(|j| n(0, j)).collect();
        giro.extend((0..righe - 1).map(|i| n(i, COLONNE)));
        giro.extend((1..=COLONNE).rev().map(|j| n(righe - 1, j)));
        giro.extend((1..righe).rev().map(|i| n(i, 0)));
        giro.dedup_by(|a, b| punti[*a as usize].distance(punti[*b as usize]) < 0.01);
        let quanti = giro.len();
        let pixel = 1.0 / self.p.pixels_per_point();
        let primo_fuori = m.vertices.len() as u32;
        // Il segno dell'area dice da che parte è il fuori.
        let area: f32 = (0..quanti).map(|i| {
            let (a, b) = (punti[giro[i] as usize], punti[giro[(i + 1) % quanti] as usize]);
            a.x * b.y - b.x * a.y
        }).sum();
        for i in 0..quanti {
            let [prima, qui, dopo] = [i + quanti - 1, i, i + 1].map(|k| punti[giro[k % quanti] as usize]);
            let fuori = ((qui - prima).normalized() + (dopo - qui).normalized()).rot90().normalized() * area.signum();
            m.colored_vertex(qui + fuori * pixel, Color32::TRANSPARENT);
        }
        for i in 0..quanti {
            let j = (i + 1) % quanti;
            let (a, b) = (primo_fuori + i as u32, primo_fuori + j as u32);
            m.add_triangle(giro[i], giro[j], b);
            m.add_triangle(giro[i], b, a);
        }
        self.p.add(Shape::mesh(m));
    }

    /// Una sagoma dai bordi curvi che passano per i punti dati.
    fn curva(&self, sezioni: &[(Punto, Punto)], base: Color32, ombra: Ombra) {
        self.sagoma(&liscia(sezioni, if self.dettagli() { 6 } else { 4 }), base, ombra);
    }

    fn disco(&self, dove: Punto, rx: f32, ry: f32, base: Color32, ombra: Ombra) {
        let passi = ((rx.max(ry) * self.scala * 1.2) as usize).clamp(8, 22);
        let sezioni: Vec<_> = (0..=passi).map(|i| {
            let a = i as f32 / passi as f32 * PI;
            let (x, y) = (rx * a.sin(), dove.1 - ry * a.cos());
            ((dove.0 - x, y), (dove.0 + x, y))
        }).collect();
        self.sagoma(&sezioni, base, ombra);
    }

    /// Un rettangolo con gli angoli tondi, dato per centro e misure.
    fn blocco(&self, dove: Punto, largo: f32, alto: f32, raggio: f32, base: Color32, ombra: Ombra) {
        let r = raggio.min(largo / 2.0).min(alto / 2.0);
        let mut sezioni = vec![];
        for (cy, da) in [(dove.1 - alto / 2.0 + r, 0.0), (dove.1 + alto / 2.0 - r, PI / 2.0)] {
            for i in 0..=4 {
                let a = da + i as f32 / 4.0 * PI / 2.0;
                let (x, y) = (largo / 2.0 - r + r * a.sin(), cy - r * a.cos());
                sezioni.push(((dove.0 - x, y), (dove.0 + x, y)));
            }
        }
        // Qualche riga in mezzo, così la luce dei LED sfuma bene anche sui pezzi grandi.
        let (a, b) = (sezioni[4], sezioni[5]);
        let mezzo = |q: f32| ((a.0.0, a.0.1 + (b.0.1 - a.0.1) * q), (a.1.0, a.1.1 + (b.1.1 - a.1.1) * q));
        sezioni.splice(5..5, (1..6).map(|i| mezzo(i as f32 / 6.0)));
        self.sagoma(&sezioni, base, ombra);
    }

    fn linea(&self, punti: &[Punto], largo: f32, colore: Color32) {
        self.p.line(punti.iter().map(|p| self.q(*p)).collect(), Stroke::new(largo * self.scala, colore));
    }

    /// Un LED: il nucleo quasi bianco, il bordo del suo colore e un alone.
    fn led(&self, dove: Punto, largo: f32, alto: f32, raggio: f32) {
        let Some(c) = self.luce else {
            self.blocco(dove, largo, alto, raggio, SPENTO, Piano);
            return;
        };
        self.alone(dove, largo.max(alto) * 1.3, 0.5);
        self.blocco(dove, largo, alto, raggio, c, Led);
        self.blocco(dove, largo * 0.66, alto * 0.56, raggio * 0.56, nucleo(c), Led);
    }

    /// Un cappello o un pulsante dell'impugnatura.
    fn bottone(&self, dove: Punto, r: f32, tono: Color32) {
        self.disco(dove, r, r, NERO, Piatto);
        self.disco((dove.0, dove.1 - r * 0.1), r * 0.72, r * 0.72, tono, Piano);
    }

    fn vite(&self, dove: Punto) {
        if self.dettagli() {
            self.disco(dove, 1.5, 1.5, NERO, Piatto);
            self.disco(dove, 0.9, 0.9, CHIARO, Piatto);
        }
    }

    /// Un interruttore a levetta, su o giù.
    fn levetta(&self, (x, y): Punto, su: bool, grande: f32) {
        let v = if su { -grande } else { grande };
        self.disco((x, y), 3.0 * grande, 3.0 * grande, NERO, Piatto);
        self.disco((x, y), 2.1 * grande, 2.1 * grande, CHIARO, Piano);
        let mut asta = [((x - 0.9 * grande, y), (x + 0.9 * grande, y)), ((x - 1.6 * grande, y + 6.6 * v), (x + 1.6 * grande, y + 6.6 * v))];
        asta.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
        self.sagoma(&asta, METALLO, Tondo);
        self.disco((x, y + 6.6 * v), 1.6 * grande, 1.6 * grande, METALLO, Tondo);
    }

    fn manopola(&self, dove: Punto, r: f32) {
        self.disco((dove.0, dove.1 + r * 0.12), r * 1.1, r * 1.1, NERO, Piatto);
        self.disco(dove, r, r, CORPO, Piano);
        self.disco(dove, r * 0.7, r * 0.7, CHIARO, Piano);
        self.linea(&[(dove.0, dove.1 - r * 0.3), (dove.0 + r * 0.05, dove.1 - r * 0.88)], r * 0.16, stile::TESTO);
    }

    fn scritta(&self, dove: Punto, testo: &str, alta: f32) {
        if self.scala > 1.2 {
            let carattere = FontId::new(alta * self.scala, FontFamily::Proportional);
            self.p.text(self.q(dove), Align2::CENTER_CENTER, testo, carattere, stile::TESTO);
        }
    }
}

/// I dispositivi.
impl Tela<'_> {
    /// Base squadrata a due piani, impugnatura larga con l'appoggio per la mano.
    fn virpil(&mut self) {
        self.illumina(vec![
            Lume { dove: (-3.0, 16.0), raggio: 36.0, forza: 0.62 },
            Lume { dove: (0.0, 89.0), raggio: 32.0, forza: 0.65 },
        ]);
        // Base
        self.sagoma(&[((-27.0, 77.0), (27.0, 77.0)), ((-36.0, 85.0), (36.0, 85.0))], CORPO, Piano);
        self.blocco((0.0, 91.5), 74.0, 14.0, 2.5, SCURO, Piano);
        self.linea(&[(-35.5, 85.0), (35.5, 85.0)], 0.7, self.tinta(CHIARO, (0.0, 80.0)));
        self.blocco((0.0, 91.5), 40.0, 5.6, 2.8, NERO, Piatto);
        self.led((0.0, 91.5), 36.0, 2.8, 1.4);
        for x in [-32.0, 32.0] {
            self.vite((x, 91.5));
        }
        self.disco((0.0, 78.5), 15.0, 4.0, NERO, Piatto);
        self.disco((0.0, 77.0), 12.0, 3.0, SCURO, Tondo);
        self.blocco((0.0, 73.0), 9.0, 9.0, 1.0, CHIARO, Tondo);
        // Impugnatura
        self.curva(&[((-9.0, 28.0), (13.0, 26.0)), ((-7.0, 38.0), (13.0, 38.0)), ((-5.0, 50.0), (13.5, 50.0)),
            ((-6.0, 60.0), (13.0, 61.0)), ((-7.0, 69.0), (10.0, 69.0))], CORPO, Tondo);
        self.curva(&[((-15.0, 61.5), (4.0, 61.0)), ((-17.0, 65.0), (15.0, 64.0)), ((-13.0, 69.5), (13.0, 69.5))], CHIARO, Piano);
        // Grilletto
        self.curva(&[((-13.0, 32.0), (-7.0, 32.0)), ((-15.0, 38.0), (-10.5, 38.0)), ((-13.0, 45.0), (-10.0, 44.0))], CHIARO, Tondo);
        // Testa
        self.curva(&[((-11.0, 6.0), (5.0, 4.0)), ((-20.0, 9.0), (14.0, 8.0)), ((-22.0, 17.0), (17.0, 17.0)),
            ((-19.0, 26.0), (16.0, 26.0)), ((-10.0, 32.0), (13.0, 32.0))], CHIARO, Piano);
        self.bottone((-14.0, 14.5), 4.6, SCURO);
        self.bottone((9.0, 13.0), 4.6, SCURO);
        self.bottone((6.0, 25.0), 3.8, SCURO);
        if self.dettagli() {
            self.bottone((-10.0, 25.0), 2.4, METALLO);
            self.linea(&[(12.0, 38.0), (12.5, 50.0), (12.0, 58.0)], 0.7, SCURO);
        }
        self.disco((-2.5, 16.0), 5.6, 5.6, NERO, Piatto);
        self.led((-2.5, 16.0), 7.6, 7.6, 3.8);
    }

    /// Base tonda e bassa con l'anello di luce, impugnatura sottile e diritta.
    fn ursa(&mut self) {
        // La sua luce ha solo l'intensità, non il colore.
        self.luce = self.luce.map(|c| Color32::from_gray(c.r().max(c.g()).max(c.b())));
        self.illumina(vec![
            Lume { dove: (-24.0, 88.0), raggio: 34.0, forza: 0.55 },
            Lume { dove: (0.0, 90.0), raggio: 42.0, forza: 0.6 },
            Lume { dove: (24.0, 88.0), raggio: 34.0, forza: 0.55 },
        ]);
        self.disco((0.0, 88.0), 45.0, 11.0, SCURO, Piano);
        let anello = |ry: f32, alto: f32| -> Vec<(Punto, Punto)> {
            (0..=24).map(|i| {
                let a = (0.04 + 0.92 * i as f32 / 24.0) * PI;
                let (x, y) = (-43.0 * a.cos(), 85.0 + ry * a.sin());
                ((x, y), (x, y + alto))
            }).collect()
        };
        self.sagoma(&anello(9.3, 2.8), self.luce.unwrap_or(SPENTO), Led);
        self.disco((0.0, 83.5), 41.0, 9.0, CORPO, Piano);
        self.curva(&[((-9.0, 69.0), (12.0, 69.0)), ((-14.0, 76.0), (16.0, 76.0)), ((-27.0, 82.0), (27.0, 82.0))], SCURO, Tondo);
        // Manetta sulla base
        self.blocco((30.0, 79.0), 4.0, 11.0, 1.5, CHIARO, Tondo);
        self.blocco((30.0, 73.5), 9.0, 4.0, 2.0, METALLO, Piano);
        // Impugnatura
        self.curva(&[((-6.0, 24.0), (11.0, 24.0)), ((-5.0, 36.0), (10.0, 36.0)), ((-3.0, 48.0), (11.0, 48.0)),
            ((-5.0, 60.0), (11.0, 60.0)), ((-9.0, 72.0), (12.0, 72.0))], CORPO, Tondo);
        self.curva(&[((-10.0, 31.0), (-4.0, 31.0)), ((-12.0, 37.0), (-7.5, 37.0)), ((-9.5, 44.0), (-6.0, 43.0))], METALLO, Tondo);
        self.blocco((-1.0, 6.5), 11.0, 7.0, 2.5, SCURO, Piano);
        self.curva(&[((-12.0, 9.0), (10.0, 9.0)), ((-16.0, 12.0), (14.0, 12.0)), ((-17.0, 27.0), (14.0, 27.0)), ((-12.0, 32.0), (12.0, 31.0))], CHIARO, Piano);
        self.bottone((-8.5, 18.0), 4.8, SCURO);
        self.bottone((6.0, 17.0), 4.0, SCURO);
        self.bottone((1.0, 26.5), 2.8, SCURO);
    }

    /// Base larga a cuneo con tre pulsanti davanti, soffietto e impugnatura curva col LED in cima.
    fn vkb(&mut self) {
        self.illumina(vec![
            Lume { dove: (0.0, 9.0), raggio: 30.0, forza: 0.6 },
            Lume { dove: (-10.0, 24.0), raggio: 24.0, forza: 0.4 },
            Lume { dove: (0.0, 90.0), raggio: 30.0, forza: 0.6 },
        ]);
        self.curva(&[((-26.0, 79.0), (26.0, 79.0)), ((-38.0, 84.0), (38.0, 84.0)), ((-46.0, 92.0), (46.0, 92.0)), ((-44.0, 98.5), (44.0, 98.5))], SCURO, Piano);
        for (i, tono) in [NERO, CORPO, NERO, CORPO].into_iter().enumerate() {
            let i = i as f32;
            self.disco((0.0, 81.0 - i * 3.2), 19.0 - i * 2.6, 3.6, tono, Tondo);
        }
        for x in [-30.0, -21.0, 21.0, 30.0] {
            self.blocco((x, 91.5), 6.0, 3.6, 1.4, CHIARO, Piano);
        }
        self.led((0.0, 91.5), 9.0, 3.4, 1.7);
        self.curva(&[((-10.0, 20.0), (12.0, 18.0)), ((-3.0, 32.0), (15.0, 31.0)), ((1.0, 45.0), (17.0, 46.0)),
            ((-2.0, 58.0), (14.0, 60.0)), ((-8.0, 70.0), (9.0, 71.0))], CORPO, Tondo);
        self.curva(&[((-8.0, 31.0), (-1.0, 30.0)), ((-11.0, 38.0), (-5.0, 38.0)), ((-7.0, 46.0), (-3.0, 45.0))], METALLO, Tondo);
        self.curva(&[((-5.0, 7.0), (5.0, 6.0)), ((-15.0, 13.0), (14.0, 11.0)), ((-19.0, 23.0), (16.0, 21.0)), ((-14.0, 31.0), (14.0, 31.0))], CHIARO, Piano);
        self.blocco((-0.5, 9.5), 17.0, 6.0, 3.0, NERO, Piatto);
        self.led((-0.5, 9.5), 14.5, 3.8, 1.9);
        self.led((-9.5, 21.5), 11.0, 11.0, 5.5);
        self.bottone((-9.5, 21.5), 4.0, SCURO);
        self.bottone((7.0, 20.5), 4.2, SCURO);
    }

    /// Pannello inclinato: tasti quadrati luminosi, levette e due manopole.
    fn pannello(&mut self) {
        let colonne = [-30.0, -10.0, 10.0, 30.0];
        self.illumina(vec![
            Lume { dove: (-20.0, 38.0), raggio: 46.0, forza: 0.6 },
            Lume { dove: (20.0, 38.0), raggio: 46.0, forza: 0.6 },
        ]);
        self.blocco((0.0, 52.0), 94.0, 84.0, 6.0, SCURO, Piano);
        self.blocco((0.0, 49.0), 88.0, 76.0, 4.0, CORPO, Piano);
        for x in colonne {
            for y in [25.0, 45.0] {
                self.tasto((x, y), 15.0);
            }
        }
        for x in [-30.0, -10.0] {
            self.levetta((x, 72.0), x < -20.0, 1.3);
        }
        self.manopola((10.0, 71.0), 7.0);
        self.manopola((30.0, 71.0), 7.0);
    }

    fn tasto(&self, dove: Punto, lato: f32) {
        self.blocco(dove, lato + 2.0, lato + 2.0, 3.0, NERO, Piatto);
        self.led(dove, lato - 1.0, lato - 1.0, 2.2);
    }

    /// Fila di levette, chiave di avviamento, e a destra il carrello: tre luci e la leva.
    fn switch_panel(&mut self) {
        let lampade = [(11.0, 52.0, "N", -8.0), (1.0, 65.0, "L", 8.0), (21.0, 65.0, "R", 8.0)];
        self.illumina(vec![Lume { dove: (11.0, 60.0), raggio: 34.0, forza: 0.6 }]);
        self.blocco((0.0, 50.0), 98.0, 66.0, 4.0, SCURO, Piano);
        self.blocco((0.0, 49.0), 94.0, 61.0, 3.0, CORPO, Piano);
        for i in 0..7 {
            self.levetta((-39.0 + 13.0 * i as f32, 32.0), i % 3 != 1, 1.1);
        }
        self.manopola((-28.0, 60.0), 11.0);
        for (x, y, nome, scarto) in lampade {
            self.disco((x, y), 5.4, 5.4, NERO, Piatto);
            self.led((x, y), 8.0, 8.0, 4.0);
            self.scritta((x, y + scarto), nome, 5.0);
        }
        self.blocco((38.0, 60.0), 5.0, 28.0, 2.5, NERO, Piatto);
        self.blocco((38.0, 58.0), 3.0, 18.0, 1.0, METALLO, Tondo);
        self.disco((38.0, 68.0), 7.0, 7.0, NERO, Piatto);
        self.disco((38.0, 68.0), 6.0, 6.0, CHIARO, Piano);
        self.disco((38.0, 68.0), 2.6, 2.6, SCURO, Piatto);
    }

    /// Selettore, schermo con le cifre, otto tasti in fila e la manopola a destra.
    fn multi_panel(&mut self) {
        self.illumina((0..3).map(|i| Lume { dove: (-30.0 + 30.0 * i as f32, 69.0), raggio: 32.0, forza: 0.55 }).collect());
        self.blocco((0.0, 50.0), 98.0, 66.0, 4.0, SCURO, Piano);
        self.blocco((0.0, 49.0), 94.0, 61.0, 3.0, CORPO, Piano);
        self.manopola((-33.0, 38.0), 9.0);
        self.blocco((3.0, 38.0), 44.0, 27.0, 2.0, NERO, Piatto);
        for riga in [32.0, 44.0] {
            for i in 0..5 {
                self.cifra((-13.0 + 8.0 * i as f32, riga));
            }
        }
        self.manopola((37.0, 38.0), 8.0);
        for i in 0..8 {
            let x = -38.5 + 11.0 * i as f32;
            self.blocco((x, 69.0), 10.0, 9.0, 1.6, NERO, Piatto);
            self.led((x, 69.0), 8.4, 7.4, 1.2);
        }
    }

    /// Una cifra a sette segmenti, spenta: mentre si comandano i tasti lo schermo non si usa.
    fn cifra(&self, (x, y): Punto) {
        let spenta = Color32::from_rgb(44, 47, 51);
        for riga in [-4.0, 0.0, 4.0] {
            self.linea(&[(x - 1.6, y + riga), (x + 1.6, y + riga)], 1.0, spenta);
        }
        for lato in [-2.2, 2.2] {
            self.linea(&[(x + lato, y - 3.4), (x + lato, y - 0.6)], 1.0, spenta);
            self.linea(&[(x + lato, y + 0.6), (x + lato, y + 3.4)], 1.0, spenta);
        }
    }

    /// Un nastro ondulato, con i LED uno dopo l'altro e i cavi a un capo.
    fn strip(&mut self) {
        // A passi uguali lungo la curva, se no i LED si ammassano nelle pieghe.
        let onda = |x: f32| (x, 50.0 - 23.0 * ((x + 4.0) / 78.0 * TAU).sin());
        let fitti: Vec<Punto> = (0..=200).map(|i| onda(-41.0 + 0.415 * i as f32)).collect();
        let mut strada = vec![0.0];
        for w in fitti.windows(2) {
            strada.push(strada[strada.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
        }
        let tratto = |q: f32| {
            let meta = q * strada[200];
            let i = strada.partition_point(|s| *s < meta).clamp(2, 198);
            let lungo = vec2(fitti[i + 2].0 - fitti[i - 2].0, fitti[i + 2].1 - fitti[i - 2].1).normalized();
            (fitti[i], lungo)
        };
        // Un pezzo di nastro lungo `l` e largo `h`, girato come la curva in quel punto.
        let pezzo = |q: f32, l: f32, h: f32| {
            let ((x, y), a) = tratto(q);
            let n = a.rot90();
            let angolo = |s: f32, t: f32| (x + a.x * s * l + n.x * t * h, y + a.y * s * l + n.y * t * h);
            [(angolo(-0.5, 0.5), angolo(-0.5, -0.5)), (angolo(0.5, 0.5), angolo(0.5, -0.5))]
        };
        let quanti = if self.dettagli() { 9 } else { 6 };
        let posto = |i: usize| (i as f32 + 0.5) / quanti as f32;
        self.illumina((0..quanti).map(|i| Lume { dove: tratto(posto(i)).0, raggio: 24.0, forza: 0.3 }).collect());
        let inizio = tratto(0.0).0;
        for (scarto, colore) in [(-2.5, CHIARO), (0.0, METALLO), (2.5, CHIARO)] {
            self.linea(&[(inizio.0 - 7.0, inizio.1 + scarto - 5.0), (inizio.0 + 1.0, inizio.1 + scarto)], 1.2, colore);
        }
        let nastro: Vec<_> = (0..=60).map(|i| pezzo(i as f32 / 60.0, 0.0, 15.0)[0]).collect();
        self.sagoma(&nastro, CORPO, Piatto);
        for i in 0..quanti {
            if i > 0 && self.dettagli() {
                for h in [-0.28, 0.28] {
                    let ((x, y), a) = tratto(i as f32 / quanti as f32);
                    self.disco((x + a.rot90().x * 15.0 * h, y + a.rot90().y * 15.0 * h), 1.4, 1.4, RAME, Piatto);
                }
            }
            self.alone(tratto(posto(i)).0, 13.0, 0.5);
            self.sagoma(&pezzo(posto(i), 9.4, 9.4), Color32::from_rgb(200, 203, 208), Led);
            let luce = self.luce.unwrap_or(SPENTO);
            self.sagoma(&pezzo(posto(i), 7.6, 7.6), luce, Led);
            if self.luce.is_some() {
                self.sagoma(&pezzo(posto(i), 4.4, 4.4), nucleo(luce), Led);
            }
        }
    }
}

/// Lo stesso colore, ma da sommare a quello che c'è sotto invece di coprirlo.
fn somma(c: Color32) -> Color32 {
    Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), 0)
}

/// Il centro di un LED acceso, quasi bianco se il colore è vivo: un LED nero resta nero.
fn nucleo(c: Color32) -> Color32 {
    c.lerp_to_gamma(Color32::WHITE, 0.4 * c.r().max(c.g()).max(c.b()) as f32 / 255.0)
}

fn scala_tono(c: Color32, quanto: f32) -> Color32 {
    let v = |x: u8| (x as f32 * quanto).min(255.0) as u8;
    Color32::from_rgb(v(c.r()), v(c.g()), v(c.b()))
}

/// Aggiunge punti tra le sezioni, lungo una curva morbida che passa da tutte (Catmull-Rom).
fn liscia(sezioni: &[(Punto, Punto)], passi: usize) -> Vec<(Punto, Punto)> {
    let ultimo = sezioni.len() - 1;
    let mut tutte = vec![sezioni[0]];
    for i in 0..ultimo {
        let [a, b, c, d] = [i.saturating_sub(1), i, i + 1, (i + 2).min(ultimo)].map(|k| sezioni[k]);
        for passo in 1..=passi {
            let t = passo as f32 / passi as f32;
            let v = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            let punto = |a: Punto, b: Punto, c: Punto, d: Punto| (v(a.0, b.0, c.0, d.0), v(a.1, b.1, c.1, d.1));
            tutte.push((punto(a.0, b.0, c.0, d.0), punto(a.1, b.1, c.1, d.1)));
        }
    }
    tutte
}

#[cfg(test)]
mod prove {
    use super::*;
    use eframe::egui::{self, RawInput, epaint::ClippedShape, pos2};

    const TUTTI: [Disegno; 10] = [
        Disegno::Virpil { destro: true },
        Disegno::Virpil { destro: false },
        Disegno::Ursa { destro: true },
        Disegno::Ursa { destro: false },
        Disegno::Vkb { destro: true },
        Disegno::Vkb { destro: false },
        Disegno::Pannello,
        Disegno::SwitchPanel,
        Disegno::MultiPanel,
        Disegno::Strip,
    ];

    fn forme(area: Rect, quale: Disegno, luce: Color32, acceso: bool) -> Vec<ClippedShape> {
        let ctx = egui::Context::default();
        let foglio = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 900.0))), ..Default::default() };
        let mut esito = ctx.run_ui(foglio, |ui| dispositivo(ui.painter(), area, quale, luce, acceso));
        esito.textures_delta.clear();
        esito.shapes
    }

    /// A LED spenti non c'è alone: tutto deve stare nell'area. Con l'alone può uscire, ma di poco.
    #[test]
    fn ogni_disegno_sta_nella_sua_area() {
        for quale in TUTTI {
            for misure in [vec2(16.0, 16.0), vec2(48.0, 48.0), vec2(96.0, 60.0), vec2(220.0, 300.0)] {
                let area = Rect::from_min_size(pos2(200.0, 200.0), misure);
                for (luce, acceso) in [(Color32::RED, false), (Color32::WHITE, true), (Color32::BLACK, true)] {
                    let lato = misure.x.min(misure.y);
                    let margine = if acceso { lato * 0.4 } else { lato * 0.03 + 1.5 };
                    let forme = forme(area, quale, luce, acceso);
                    assert!(!forme.is_empty());
                    for f in forme {
                        let r = f.shape.visual_bounding_rect();
                        if r.is_positive() {
                            assert!(r.is_finite() && area.expand(margine).contains_rect(r), "{quale:?} {misure:?} {acceso}: {r:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn un_area_vuota_o_rotta_non_disegna_niente() {
        for area in [Rect::ZERO, Rect::NOTHING, Rect::EVERYTHING, Rect::NAN] {
            assert!(forme(area, Disegno::Pannello, Color32::RED, true).iter().all(|f| !matches!(f.shape, Shape::Mesh(_))));
        }
    }
}
