//! Placement de la fenêtre : accrochage aux bords de la zone utilisable de l'écran.
//! Toutes les coordonnées sont des pixels physiques, origines négatives comprises.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Garde la fenêtre dans la zone utilisable, sans accrochage.
pub fn clamp_into(bounds: Bounds, area: Bounds) -> Bounds {
    let right = area.left.max(area.right - bounds.width());
    let bottom = area.top.max(area.bottom - bounds.height());
    Bounds::new(bounds.left.clamp(area.left, right), bounds.top.clamp(area.top, bottom), bounds.width(), bounds.height())
}

/// Garde la fenêtre dans la zone utilisable et la colle à un bord situé à moins de `distance`.
pub fn snap(bounds: Bounds, area: Bounds, distance: i32) -> Bounds {
    let right = area.left.max(area.right - bounds.width());
    let bottom = area.top.max(area.bottom - bounds.height());
    let mut x = bounds.left.clamp(area.left, right);
    let mut y = bounds.top.clamp(area.top, bottom);
    if x - area.left <= distance {
        x = area.left;
    } else if right - x <= distance {
        x = right;
    }
    if y - area.top <= distance {
        y = area.top;
    } else if bottom - y <= distance {
        y = bottom;
    }
    Bounds::new(x, y, bounds.width(), bounds.height())
}

impl Bounds {
    fn inflated(&self, by: i32) -> Bounds {
        Bounds { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    pub fn contains(&self, other: &Bounds) -> bool {
        other.left >= self.left && other.top >= self.top && other.right <= self.right && other.bottom <= self.bottom
    }

    /// Surface commune aux deux rectangles ; nulle s'ils ne se recouvrent pas.
    pub fn overlap(&self, other: &Bounds) -> i64 {
        let width = (self.right.min(other.right) - self.left.max(other.left)).max(0) as i64;
        let height = (self.bottom.min(other.bottom) - self.top.max(other.top)).max(0) as i64;
        width * height
    }
}

/// Position d'une fenêtre de taille `size` à côté du widget : à droite, à gauche, au-dessus,
/// au-dessous, puis dans les coins de chaque zone utilisable (celle du widget en premier),
/// à `gap` du widget. Sans place libre nulle part, la position qui le recouvre le moins.
pub fn beside(size: (i32, i32), widget: Bounds, areas: &[Bounds], gap: i32) -> (i32, i32) {
    let (width, height) = size;
    let mut fallback: Option<(Bounds, i64)> = None;
    for area in areas {
        let candidates = [
            (widget.right + gap, widget.top),
            (widget.left - width - gap, widget.top),
            (widget.left, widget.top - height - gap),
            (widget.left, widget.bottom + gap),
            (area.left, area.top),
            (area.right - width, area.top),
            (area.left, area.bottom - height),
            (area.right - width, area.bottom - height),
        ];
        for (x, y) in candidates {
            let placed = clamp_into(Bounds::new(x, y, width, height), *area);
            if area.contains(&placed) && placed.overlap(&widget.inflated(gap)) == 0 {
                return (placed.left, placed.top);
            }
            let overlap = placed.overlap(&widget);
            if fallback.is_none_or(|(_, least)| overlap < least) {
                fallback = Some((placed, overlap));
            }
        }
    }
    fallback.map_or((widget.left, widget.top), |(placed, _)| (placed.left, placed.top))
}

/// Point de prise du déplacement : la référence reste la même pendant tout le geste,
/// pour que l'accrochage n'efface jamais les petits mouvements de la souris.
#[derive(Default)]
pub struct WindowDrag {
    grab: Option<(i32, i32)>,
}

impl WindowDrag {
    pub fn begin(&mut self, pointer: (i32, i32), bounds: Bounds) {
        self.grab = Some((pointer.0 - bounds.left, pointer.1 - bounds.top));
    }

    pub fn end(&mut self) {
        self.grab = None;
    }

    pub fn bounds_at(&self, pointer: (i32, i32), proposed: Bounds) -> Bounds {
        match self.grab {
            Some((dx, dy)) => Bounds::new(pointer.0 - dx, pointer.1 - dy, proposed.width(), proposed.height()),
            None => proposed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Bounds = Bounds { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn accroche_aux_quatre_bords() {
        assert_eq!(snap(Bounds::new(6, 300, 322, 174), AREA, 8), Bounds::new(0, 300, 322, 174));
        assert_eq!(snap(Bounds::new(1592, 300, 322, 174), AREA, 8), Bounds::new(1598, 300, 322, 174));
        assert_eq!(snap(Bounds::new(500, 7, 322, 174), AREA, 8), Bounds::new(500, 0, 322, 174));
        assert_eq!(snap(Bounds::new(500, 860, 322, 174), AREA, 8), Bounds::new(500, 866, 322, 174));
    }

    #[test]
    fn libre_au_dela_de_la_distance() {
        let free = Bounds::new(9, 300, 322, 174);
        assert_eq!(snap(free, AREA, 8), free);
    }

    #[test]
    fn reste_dans_la_zone_utilisable() {
        assert_eq!(snap(Bounds::new(-50, 2000, 322, 174), AREA, 8), Bounds::new(0, 866, 322, 174));
        assert_eq!(clamp_into(Bounds::new(5000, -30, 322, 174), AREA), Bounds::new(1598, 0, 322, 174));
    }

    #[test]
    fn ecran_a_origine_negative() {
        let left_screen = Bounds { left: -2560, top: 0, right: 0, bottom: 1400 };
        assert_eq!(snap(Bounds::new(-2555, 100, 322, 174), left_screen, 8), Bounds::new(-2560, 100, 322, 174));
        assert_eq!(snap(Bounds::new(-326, 100, 322, 174), left_screen, 8), Bounds::new(-322, 100, 322, 174));
    }

    #[test]
    fn fenetre_plus_grande_que_la_zone() {
        let small = Bounds { left: 0, top: 0, right: 200, bottom: 100 };
        assert_eq!(snap(Bounds::new(40, 40, 322, 174), small, 8), Bounds::new(0, 0, 322, 174));
    }

    #[test]
    fn fenetre_placee_a_cote_du_widget() {
        let size = (576, 729);
        // Widget en bas à droite : pas de place à droite, la fenêtre va à gauche.
        let widget = Bounds::new(1574, 842, 322, 174);
        assert_eq!(beside(size, widget, &[AREA], 12), (1574 - 576 - 12, 1040 - 729));
        // Widget en haut à gauche : la fenêtre va à droite, alignée en haut.
        assert_eq!(beside(size, Bounds::new(0, 0, 322, 174), &[AREA], 12), (334, 0));
        // Aucune place sur un petit écran : le second écran est utilisé.
        let small = Bounds { left: 0, top: 0, right: 800, bottom: 760 };
        let second = Bounds { left: 800, top: 0, right: 2720, bottom: 1040 };
        let centered = Bounds::new(240, 300, 322, 174);
        assert_eq!(beside(size, centered, &[small, second], 12), (800, 300));
        // Un seul écran trop petit : la position qui recouvre le moins le widget.
        let edge = Bounds::new(470, 300, 322, 174);
        let (x, y) = beside(size, edge, &[small], 12);
        let placed = Bounds::new(x, y, 576, 729);
        assert!(small.contains(&placed));
        assert_eq!(placed.overlap(&edge), 106 * 174);
        assert_eq!(beside(size, centered, &[], 12), (240, 300));
    }

    #[test]
    fn le_point_de_prise_reste_la_reference() {
        let mut drag = WindowDrag::default();
        let proposed = Bounds::new(0, 0, 322, 174);
        assert_eq!(drag.bounds_at((500, 500), proposed), proposed);
        drag.begin((110, 220), Bounds::new(100, 200, 322, 174));
        assert_eq!(drag.bounds_at((115, 220), proposed), Bounds::new(105, 200, 322, 174));
        // Accroché à gauche, un petit mouvement de plus doit finir par détacher la fenêtre.
        assert_eq!(snap(drag.bounds_at((19, 220), proposed), AREA, 8), Bounds::new(9, 200, 322, 174));
        assert_eq!(snap(drag.bounds_at((18, 220), proposed), AREA, 8), Bounds::new(0, 200, 322, 174));
        drag.end();
        assert_eq!(drag.bounds_at((500, 500), proposed), proposed);
    }
}
