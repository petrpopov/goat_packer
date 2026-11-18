//! The behaviour switches between the four builds, one function each (design §3.1 version
//! matrix, spec 01 §7, spec 02 §2.10). Every switch cites where the behaviour was read, so a
//! reviewer can check it without reading the generator.

use super::{Family, Flavour};
use crate::gcode_collisions::TowerLines;
use crate::paint::StateCoding;

/// What `support_critical_regions_only` keeps (spec 01 §3.7, design §3.1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CriticalOnly {
    /// B: cantilevers; on enforcer layers whole cantilever / sharp-tail clusters, the rest cut
    /// to the grown enforcers, big flats united.
    Bambu,
    /// O/R/S: cantilevers, enforced areas and sharp-tail supports.
    Orca,
}

/// How small overhang clusters are recognised (spec 01 §3.6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SmallOverhang {
    /// B: per-layer narrow width and area averages, then the 2.5w erosion bbox rule.
    Bambu,
    /// O/R/S: the outline eroded by w is narrower than 2w in X or Y.
    Orca,
}

/// Merge bucket size of the branch merging (spec 02 §4.3, nondeterminism S2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeBucket {
    /// 4 if ⌊(n+2)/4⌋ ≥ T (thread arena size), else 2.
    ThreadCount,
    /// R: always the T = 1 class.
    FixedFour,
}

/// The foot flare drawn under a branch standing on the bed (02.09): at the bed the radius is
/// the trunk's plus `extra_mm` (at most the 7.5 mm foot), narrowing to the trunk with a
/// quadratic ease (steepest at the bed, tangent to the trunk) over the height a mean slope of
/// `mean_slope_degrees` needs; a root branch too short for that height gets a smaller flare.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateFoot {
    pub extra_mm: f64,
    pub mean_slope_degrees: f64,
}

/// Shape of a branch root standing on the bed (spec 03 §3.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootCap {
    Hemisphere,
    FlatFoot,
}

/// How the first-layer support expansion is applied (spec 03 §4.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FirstLayerExpansion {
    /// B: −1 means an automatic 2 mm, grown in steps.
    AutoSteps,
    /// O/R/S: max(0, expansion − fine step).
    MinusFine,
}

/// `bed_exclude_area` encoding in the project (design §3.1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExclusionEncoding {
    /// B: groups of four points, each a rectangle.
    Rectangles,
    /// Orca builds: one polygon.
    Polygon,
}

/// The GUI's toolpath-vs-exclusion check (design §3.1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuiExclusionCheck {
    /// B: every segment, exact.
    EverySegment,
    /// S: convex hull of all toolpaths against the exclusion boxes.
    ConvexHull,
    /// O/R: none.
    None,
}

/// The prime tower's chamfer rings above the first layer (spec 04 §4.6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TowerChamfer {
    /// B: always on, at most 3 mm, one loop narrower per layer.
    Always,
    /// S: with `prime_tower_brim_chamfer`, up to its max width.
    Setting,
    /// O/R: L0 brim only.
    Never,
}

/// Who moves the tower anchor and when (spec 04 §6, design §6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnchorClamp {
    /// B: the GUI clamps to [15, bed − estimate − 15] when the project is opened.
    GuiOnOpen,
    /// O: kept on open and on CLI slices.
    Never,
    /// R: CLI and GUI clamp on every slice, snapping within 5 mm.
    EverySlice,
    /// S: the GUI clamps with 1 + `prime_tower_brim_width` on every scene reload.
    EveryReload,
}

impl Flavour {
    fn is_bambu(self) -> bool {
        self.family() == Family::Bambu
    }

    /// Branch distance / angle / diameter keys: B the plain keys, Orca builds `*_organic`
    /// (B `TreeSupportCommon.hpp:82-83`, O `:85-86`).
    pub fn uses_organic_keys(self) -> bool {
        !self.is_bambu()
    }

    /// B fixes the slow angle (25°), tip diameter (0.8 mm) and top rate (30 %) in code
    /// (B `TreeSupportCommon.hpp:80-89`); Orca builds read the settings.
    pub fn fixed_tree_constants(self) -> bool {
        self.is_bambu()
    }

    pub fn critical_only(self) -> CriticalOnly {
        if self.is_bambu() {
            CriticalOnly::Bambu
        } else {
            CriticalOnly::Orca
        }
    }

    /// B also calls an overhang with a ring that has no vertex near the layer below a
    /// cantilever (B `TreeSupport.cpp:1009-1050`).
    pub fn floating_ring_is_cantilever(self) -> bool {
        self.is_bambu()
    }

    pub fn merge_bucket(self) -> MergeBucket {
        if self == Flavour::Orca250 {
            MergeBucket::FixedFour
        } else {
            MergeBucket::ThreadCount
        }
    }

    /// R fixed the off-by-one that keeps blocker volumes out of the collision volumes
    /// (`TreeModelVolumes.cpp` R:525 vs O:472).
    pub fn blockers_are_obstacles(self) -> bool {
        self == Flavour::Orca250
    }

    /// B routes branches around the outside of the bed and its exclusions, in the slicing
    /// object's frame (B `TreeModelVolumes.cpp:67-88,134`; spec 02 §2.8).
    pub fn bed_is_obstacle(self) -> bool {
        self.is_bambu()
    }

    /// O `TreeSupport3D.cpp:2943-2957`: flat feet in O and R.
    pub fn root_cap(self) -> RootCap {
        match self {
            Flavour::Orca242 | Flavour::Orca250 => RootCap::FlatFoot,
            Flavour::Bambu0208 | Flavour::Bambu0209 | Flavour::Snapmaker240 => RootCap::Hemisphere,
        }
    }

    /// O/R constrain organic smoothing to linked layers (O `TreeSupport3D.cpp:3156-3202`).
    pub fn smoothing_anchored(self) -> bool {
        matches!(self, Flavour::Orca242 | Flavour::Orca250)
    }

    /// B prunes each tree to its main connected part (B `TreeSupport3D.cpp:4933-4960`).
    pub fn keeps_main_tree_only(self) -> bool {
        self.is_bambu()
    }

    pub fn first_layer_expansion(self) -> FirstLayerExpansion {
        if self.is_bambu() {
            FirstLayerExpansion::AutoSteps
        } else {
            FirstLayerExpansion::MinusFine
        }
    }

    /// R: per-nozzle support exclusion volumes and `bed_exclude_volumes`.
    pub fn has_exclusion_volumes(self) -> bool {
        self == Flavour::Orca250
    }

    /// The auto-brim thermal term: B multiplies it by 0 (B `Brim.cpp:798`).
    pub fn brim_thermal_term(self) -> bool {
        !self.is_bambu()
    }

    /// The extra 5 mm brim for thin islands (O `Brim.cpp:514-520`; B's guard is always false).
    pub fn thin_island_extra_brim(self) -> bool {
        !self.is_bambu()
    }

    /// The no-brim set is closed by one brim spacing in B and S (spec 03 §5.3).
    pub fn closes_no_brim_set(self) -> bool {
        matches!(
            self,
            Flavour::Bambu0208 | Flavour::Bambu0209 | Flavour::Snapmaker240
        )
    }

    /// Arc thresholds of the support-base connector are process-static in B/O/S (S9) and
    /// per call in R (R `Fill/FillBase.cpp:2696-2701`; spec 01 §5.5.4).
    pub fn static_arc_thresholds(self) -> bool {
        self != Flavour::Orca250
    }

    /// The direction of the roof tip lines, degrees from +X. The behaviour spec says 135° for
    /// every build (spec 01 §5.5 item 1), but the corpus says Orca builds lay them at 45°: on
    /// deterministic vanilla Orca slices (flat bridge, T-bar, goat) the model's feet match
    /// better (U1 sets: L1 symmetric difference -11 %), on the owner's Snapmaker GUI plates
    /// the largest miss falls from 1.53 to 0.95 mm (L1) and 2.65 to 1.94 mm (bands), while
    /// Bambu's slices keep matching at 135° (45° costs +30 % there).
    pub fn roof_line_angle_degrees(self) -> f64 {
        if self.is_bambu() { 135.0 } else { 45.0 }
    }

    pub fn exclusion_encoding(self) -> ExclusionEncoding {
        if self.is_bambu() {
            ExclusionEncoding::Rectangles
        } else {
            ExclusionEncoding::Polygon
        }
    }

    pub fn gui_exclusion_check(self) -> GuiExclusionCheck {
        match self {
            Flavour::Bambu0208 | Flavour::Bambu0209 => GuiExclusionCheck::EverySegment,
            Flavour::Snapmaker240 => GuiExclusionCheck::ConvexHull,
            Flavour::Orca242 | Flavour::Orca250 => GuiExclusionCheck::None,
        }
    }

    /// S warns when a part's box comes within 3.5 mm of the bed edge (strict <;
    /// S `slic3r/GUI/3DScene.cpp:1381-1401`).
    pub fn gui_body_edge_band_mm(self) -> Option<f64> {
        (self == Flavour::Snapmaker240).then_some(3.5)
    }

    /// The CLI's "toolpath outside" error code (object box + 2 mm,
    /// `GCode/GCodeProcessor.cpp:1845`); S has no such check.
    pub fn cli_outside_error_code(self) -> Option<i32> {
        match self {
            Flavour::Bambu0208 | Flavour::Bambu0209 => Some(-104),
            Flavour::Orca242 | Flavour::Orca250 => Some(-102),
            Flavour::Snapmaker240 => None,
        }
    }

    /// The ConflictChecker's collinear-overlap rule (absent in S).
    pub fn conflict_checks_collinear(self) -> bool {
        self != Flavour::Snapmaker240
    }

    /// The tower lines the ConflictChecker compares with the objects' (measured on the owner's
    /// U1 plate and read in the builds, `docs/superpowers/specs/2026-11-03-gcode-conflict-check.md`):
    /// B records the wall and the brim loops of every layer, S only the brim loops (its newer
    /// tower records no wall), O/R record nothing for a non-Bambu machine, so a support over
    /// their tower brim never warns.
    pub fn conflict_tower_lines(self) -> TowerLines {
        match self {
            Flavour::Bambu0208 | Flavour::Bambu0209 => TowerLines::All,
            Flavour::Snapmaker240 => TowerLines::BrimLoops,
            Flavour::Orca242 | Flavour::Orca250 => TowerLines::None,
        }
    }

    pub fn tower_chamfer(self) -> TowerChamfer {
        match self {
            Flavour::Bambu0208 | Flavour::Bambu0209 => TowerChamfer::Always,
            Flavour::Snapmaker240 => TowerChamfer::Setting,
            Flavour::Orca242 | Flavour::Orca250 => TowerChamfer::Never,
        }
    }

    pub fn anchor_clamp(self) -> AnchorClamp {
        match self {
            Flavour::Bambu0208 | Flavour::Bambu0209 => AnchorClamp::GuiOnOpen,
            Flavour::Orca242 => AnchorClamp::Never,
            Flavour::Orca250 => AnchorClamp::EverySlice,
            Flavour::Snapmaker240 => AnchorClamp::EveryReload,
        }
    }

    /// B cuts micro back-tracks (≤ 8 edges, ≤ 2 µm) out of section loops before closing
    /// (B `TriangleMeshSlicer.cpp:1739-1798`; spec 01 §1.3 step 4).
    pub fn removes_micro_backtracks(self) -> bool {
        self.is_bambu()
    }

    /// When printable parts sharing a layer have disjoint XY boxes, O/R/S keep only the first
    /// part's slice (O `PrintObjectSlice.cpp:288-330`, spec 01 §1.4, Q5); B keeps all.
    pub fn keeps_disjoint_parts(self) -> bool {
        self.is_bambu()
    }

    /// Elephant-foot compensation spans `elefant_foot_compensation_layers` in Orca builds
    /// and layer 0 only in B (spec 01 §1.5).
    pub fn elephant_foot_layer_setting(self) -> bool {
        !self.is_bambu()
    }

    /// B reads the raw `line_width` number for the extrudable filter; Orca resolves it
    /// against nozzle 0 (spec 01 §1.6).
    pub fn raw_line_width(self) -> bool {
        self.is_bambu()
    }

    /// Paint states of 18 and above: B chains codes of 15 (spec 01 §2.2).
    pub fn paint_state_coding(self) -> StateCoding {
        if self.is_bambu() {
            StateCoding::Bambu
        } else {
            StateCoding::Orca
        }
    }

    /// B removes grown blockers from the plain overhang and adds the enforced overhang
    /// before cantilever and sharp-tail detection (spec 01 §3.2 steps 1-2).
    pub fn paint_in_detection(self) -> bool {
        self.is_bambu()
    }

    /// Layer-0 islands seed sharp tails when their box is ≤ 6 mm in both axes (B) or in at
    /// least one axis (O/R/S) (spec 01 §3.2, §3.3).
    pub fn first_layer_seed_needs_both_axes(self) -> bool {
        self.is_bambu()
    }

    /// B adds the area, box and two-layers-below conditions to sharp-tail seeds (01 §3.2.4).
    pub fn strict_tail_seeds(self) -> bool {
        self.is_bambu()
    }

    /// B keeps every member island of a cluster per layer; O/R/S only the first (01 §3.5).
    pub fn clusters_keep_all_members(self) -> bool {
        self.is_bambu()
    }

    pub fn small_overhang(self) -> SmallOverhang {
        if self.is_bambu() {
            SmallOverhang::Bambu
        } else {
            SmallOverhang::Orca
        }
    }

    /// B grows every hand-off polygon with the sharp-tail bit by 0.2 mm; O/R/S only the
    /// sharp-tail supports (spec 01 §3.8).
    pub fn grows_sharp_tail_clusters(self) -> bool {
        self.is_bambu()
    }

    /// R simplifies the united collision by S(resolution) (spec 02 §2.3); the others leave it.
    pub fn simplifies_collision(self) -> bool {
        self == Flavour::Orca250
    }

    /// B asks for strictly simple output in S(τ) (spec 02 §1.1).
    pub fn strictly_simple(self) -> bool {
        self.is_bambu()
    }

    /// O and R support Z anti-aliasing (a moved slice plane); S and B do not (01 §1.2 rule 4).
    pub fn has_z_anti_aliasing(self) -> bool {
        matches!(self, Flavour::Orca242 | Flavour::Orca250)
    }

    /// 02.09 reads `tree_support_tip_diameter` (default 0.8, as 02.08's constant) and keeps it
    /// between the support line width and the branch diameter.
    pub fn reads_tip_diameter(self) -> bool {
        self == Flavour::Bambu0209
    }

    /// Up to 02.08 a branch near the bed widens toward the 7.5 mm foot while it descends (the
    /// foot count of spec 02 §1.2, with the extra speed that growth buys, §3.3). From 02.09 the
    /// descent keeps the plain branch radius down to the bed and the foot is drawn afterwards as
    /// a flare (`plate_foot`): the 02.09 corpus of 2026-11-05 has smaller first-layer patches
    /// (P1S 523-586 mm² against 668 in 02.08 at the same thread count) and feet shaped like
    /// `plate_foot`, while above ~12 mm (out of the foot zone) the two builds print the same.
    pub fn foot_grows_in_descent(self) -> bool {
        self != Flavour::Bambu0209
    }

    /// The flare 02.09 draws at the bottom of every branch standing on the bed (`None`: the
    /// foot comes from the descent instead, `foot_grows_in_descent`).
    pub fn plate_foot(self) -> Option<PlateFoot> {
        (self == Flavour::Bambu0209).then_some(PlateFoot {
            extra_mm: 1.2,
            mean_slope_degrees: 12.0,
        })
    }

    /// 02.09 limits how far a merge may reach across the gap between two influence areas: no
    /// longer the whole radius difference, but at most two layers of fast movement or 3/4 of
    /// the bigger radius (whichever is smaller), never less than half a line width, never
    /// postponing a merge beyond 30 layers of movement, and never above the radius difference.
    /// A thick trunk no longer swallows a thin branch several millimetres away in one layer
    /// (02.09 lands more, closer separate feet next to a trunk than 02.08 at the same threads).
    pub fn caps_merge_reach(self) -> bool {
        self == Flavour::Bambu0209
    }

    /// Snapmaker's mixed-filament gradient and Z-dithering modes rewrite the layer ranges
    /// (S `PrintObject.cpp:3838-3900`, spec 01 §1.2.1).
    pub fn has_dithering_modes(self) -> bool {
        self == Flavour::Snapmaker240
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_matrix_rows_that_stage_a_reads() {
        use Flavour::*;
        assert_eq!(
            Flavour::ALL.map(Flavour::bed_is_obstacle),
            [true, true, false, false, false]
        );
        assert_eq!(
            Flavour::ALL.map(Flavour::merge_bucket),
            [
                MergeBucket::ThreadCount,
                MergeBucket::ThreadCount,
                MergeBucket::ThreadCount,
                MergeBucket::FixedFour,
                MergeBucket::ThreadCount
            ]
        );
        assert_eq!(Orca242.root_cap(), RootCap::FlatFoot);
        assert_eq!(Snapmaker240.root_cap(), RootCap::Hemisphere);
        assert!(!Orca250.static_arc_thresholds());
        assert!(Snapmaker240.static_arc_thresholds());
        assert!(Orca250.simplifies_collision() && !Orca242.simplifies_collision());
        assert!(Bambu0208.strictly_simple() && !Snapmaker240.strictly_simple());
    }

    /// 02.09 shares 02.08's switches except the foot and the merge reach.
    #[test]
    fn bambu_02_09_differs_from_02_08_in_the_foot_and_the_merge_reach_only() {
        use Flavour::*;
        let pair = [Bambu0208, Bambu0209];
        let same = |f: &dyn Fn(Flavour) -> String| assert_eq!(f(pair[0]), f(pair[1]));
        same(&|v| format!("{:?}", v.merge_bucket()));
        same(&|v| format!("{:?}", v.root_cap()));
        same(&|v| format!("{:?}", v.first_layer_expansion()));
        same(&|v| format!("{:?}", v.gui_exclusion_check()));
        same(&|v| format!("{:?}", v.cli_outside_error_code()));
        same(&|v| format!("{:?}", v.conflict_tower_lines()));
        same(&|v| format!("{:?}", v.tower_chamfer()));
        same(&|v| format!("{:?}", v.anchor_clamp()));
        same(&|v| format!("{} {}", v.roof_line_angle_degrees(), v.closes_no_brim_set()));
        same(&|v| format!("{:?}", v.grid()));
        assert!(Bambu0208.foot_grows_in_descent() && !Bambu0209.foot_grows_in_descent());
        assert!(Bambu0208.plate_foot().is_none() && Bambu0209.plate_foot().is_some());
        assert!(!Bambu0208.caps_merge_reach() && Bambu0209.caps_merge_reach());
        assert!(!Bambu0208.reads_tip_diameter() && Bambu0209.reads_tip_diameter());
        assert!(Snapmaker240.foot_grows_in_descent() && Snapmaker240.plate_foot().is_none());
    }
}
