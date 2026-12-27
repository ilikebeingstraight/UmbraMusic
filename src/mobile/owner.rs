//! Who a touch belongs to. Decided once, kept until the finger lifts. Pure, tested below.
//! The zones are put down again every frame by what draws them (`Touch::zone`).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Taken the moment it's touched: the seek line, a queue handle.
    Handle,
    /// A curved seek line. While waiting it can still become a vertical pull or scroll.
    Rail { sag: f32 },
    /// Moves sideways by itself: a shelf.
    Shelf,
    /// Does something when pulled sideways: the small player.
    Swipe,
    /// The player or a sheet, and which ways it can go right now.
    Pull { up: bool, down: bool },
    /// Scrolls up and down.
    List { at_top: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone { pub id: u64, pub layer: u8, pub min: (f32, f32), pub max: (f32, f32), pub kind: Kind }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Verdict { Wait, #[default] Nobody, Owner(u64) }

/// A finger that moves less than this is still a tap.
pub const SLOP: f32 = 8.0;
/// Rows and covers want a clearer move, so a sloppy scroll doesn't swipe them.
pub const SWIPE: f32 = 16.0;

impl Zone {
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        let y = match self.kind {
            Kind::Rail { sag } => y - sag * (2.0 * (x - self.min.0) / (self.max.0 - self.min.0) - 1.0).powi(2),
            _ => y,
        };
        (self.min.0..self.max.0).contains(&x) && (self.min.1..self.max.1).contains(&y)
    }
}

pub fn covered(zones: &[Zone], layer: u8, at: (f32, f32)) -> bool {
    zones.iter().any(|z| z.layer > layer && z.contains(at))
}

/// A tap, a hold and a sideways drag all start in the same band. A sheet covers it.
pub fn rail(zones: &[Zone], at: (f32, f32)) -> Option<u64> {
    let line = zones.iter().rev().find(|z| matches!(z.kind, Kind::Rail { .. }) && z.contains(at))?;
    (!covered(zones, line.layer, at)).then_some(line.id)
}

/// `edge`: how far in from the left and right Android listens for its own back gesture.
pub fn owner(zones: &[Zone], at: (f32, f32), moved: (f32, f32), width: f32, edge: f32) -> Verdict {
    let under = |z: &&Zone| z.contains(at);
    let Some(layer) = zones.iter().filter(under).filter(|z| !matches!(z.kind, Kind::Rail { .. })).map(|z| z.layer).max() else { return Verdict::Nobody };
    // What's drawn later lies on top.
    let last = |want: &dyn Fn(Kind) -> bool| zones.iter().filter(under).filter(|z| z.layer == layer).rev().find(|z| want(z.kind)).map(|z| z.id);
    // A page's own slider can run under the dock while scrolling.
    let line = rail(zones, at);
    if line.is_none() && let Some(id) = last(&|k| k == Kind::Handle) {
        return Verdict::Owner(id);
    }
    let (dx, dy) = moved;
    if dx.abs().max(dy.abs()) < SLOP {
        return Verdict::Wait;
    }
    let at_edge = at.0 < edge || at.0 > width - edge;
    if !at_edge && dx.abs() > 1.2 * dy.abs() {
        if let Some(id) = line {
            return Verdict::Owner(id);
        }
        if let Some(id) = last(&|k| k == Kind::Shelf) {
            return Verdict::Owner(id);
        }
        if dx.abs() > 1.5 * dy.abs() && let Some(id) = last(&|k| k == Kind::Swipe) {
            return if dx.abs() < SWIPE { Verdict::Wait } else { Verdict::Owner(id) };
        }
    }
    if dx.abs() > 1.5 * dy.abs() {
        return Verdict::Nobody;
    }
    let list = zones.iter().filter(under).filter(|z| z.layer == layer).rev().find_map(|z| match z.kind { Kind::List { at_top } => Some((z.id, at_top)), _ => None });
    let pull = last(&|k| matches!(k, Kind::Pull { up, down } if if dy < 0.0 { up } else { down }));
    match (pull, list) {
        // Down inside a list that isn't at its top scrolls it.
        (Some(_), Some((list, false))) if dy > 0.0 => Verdict::Owner(list),
        (Some(pull), _) => Verdict::Owner(pull),
        (None, Some((list, _))) => Verdict::Owner(list),
        (None, None) => Verdict::Nobody,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;
    fn z(id: u64, layer: u8, y: (f32, f32), kind: Kind) -> Zone { Zone { id, layer, min: (0.0, y.0), max: (412.0, y.1), kind } }
    fn go(zones: &[Zone], at: (f32, f32), moved: (f32, f32)) -> Verdict { owner(zones, at, moved, 412.0, 24.0) }

    #[test]
    fn a_shelf_in_a_page_takes_only_sideways() {
        let page = [z(1, 0, (0.0, 892.0), List { at_top: true }), z(2, 0, (300.0, 480.0), Shelf)];
        assert_eq!(go(&page, (200.0, 400.0), (3.0, 4.0)), Verdict::Wait);
        assert_eq!(go(&page, (200.0, 400.0), (12.0, 4.0)), Verdict::Owner(2));
        assert_eq!(go(&page, (200.0, 400.0), (4.0, 12.0)), Verdict::Owner(1));
        assert_eq!(go(&page, (10.0, 400.0), (30.0, 2.0)), Verdict::Nobody, "the edge is Android's");
    }
    #[test]
    fn a_row_waits_for_a_clear_swipe() {
        let list = [z(1, 0, (0.0, 892.0), List { at_top: false }), z(7, 0, (200.0, 264.0), Swipe)];
        assert_eq!(go(&list, (200.0, 230.0), (12.0, 2.0)), Verdict::Wait);
        assert_eq!(go(&list, (200.0, 230.0), (17.0, 2.0)), Verdict::Owner(7));
        assert_eq!(go(&list, (200.0, 230.0), (6.0, 12.0)), Verdict::Owner(1));
    }
    #[test]
    fn the_seek_line_always_seeks() {
        let player = [z(1, 1, (0.0, 892.0), Pull { up: true, down: true }), z(2, 1, (0.0, 412.0), Swipe), z(3, 1, (524.0, 572.0), Handle)];
        assert_eq!(go(&player, (200.0, 548.0), (0.0, 0.0)), Verdict::Owner(3));
        assert_eq!(go(&player, (200.0, 600.0), (0.0, 20.0)), Verdict::Owner(1));
        assert_eq!(go(&player, (200.0, 200.0), (-20.0, 3.0)), Verdict::Owner(2));
    }
    #[test]
    fn the_line_under_a_page_takes_only_what_goes_along_it() {
        // The page, a shelf in it, and the small player from the line at 720 down.
        let home = [z(1, 0, (0.0, 892.0), List { at_top: false }), z(2, 0, (600.0, 740.0), Shelf), z(3, 1, (720.0, 892.0), Pull { up: true, down: false }), z(4, 1, (726.0, 802.0), Swipe), z(5, 1, (700.0, 740.0), Rail { sag: 13.0 })];
        for y in [705.0, 735.0] {
            assert_eq!(go(&home, (200.0, y), (0.0, 0.0)), Verdict::Wait, "it may be a tap");
            assert_eq!(go(&home, (200.0, y), (-12.0, 3.0)), Verdict::Owner(5));
        }
        assert_eq!(go(&home, (200.0, 705.0), (3.0, -12.0)), Verdict::Owner(1), "the page scrolls over it");
        assert_eq!(go(&home, (200.0, 735.0), (3.0, -12.0)), Verdict::Owner(3), "the player comes up from it");
        assert_eq!(go(&home, (200.0, 690.0), (12.0, 3.0)), Verdict::Owner(2));
        assert_eq!(go(&home, (200.0, 760.0), (20.0, 3.0)), Verdict::Owner(4));
        assert_eq!(go(&home, (10.0, 735.0), (30.0, 2.0)), Verdict::Nobody, "the edge is Android's");
        let sheet = [home[4], z(8, 2, (300.0, 892.0), Pull { up: false, down: true })];
        assert_eq!(go(&sheet, (200.0, 735.0), (20.0, 3.0)), Verdict::Nobody, "not under a sheet");
    }
    #[test]
    fn a_sheet_closes_only_from_the_top_of_its_list() {
        let sheet = |at_top| [z(1, 0, (0.0, 892.0), List { at_top: true }), z(8, 2, (300.0, 892.0), Pull { up: false, down: true }), z(9, 2, (400.0, 892.0), List { at_top })];
        assert_eq!(go(&sheet(true), (200.0, 600.0), (0.0, 20.0)), Verdict::Owner(8));
        assert_eq!(go(&sheet(false), (200.0, 600.0), (0.0, 20.0)), Verdict::Owner(9));
        assert_eq!(go(&sheet(true), (200.0, 600.0), (0.0, -20.0)), Verdict::Owner(9));
        assert_eq!(go(&sheet(true), (200.0, 350.0), (0.0, 20.0)), Verdict::Owner(8), "its header pulls whatever the list does");
    }
}
