use exact_game::*;

pub const SAVE_CONTRACT: u32 = 1;
pub const GRID_N: usize = 80;
pub const WORLD_HALF: f32 = 26.0;
pub const WORLD_SIZE: f32 = WORLD_HALF * 2.0;
pub const WATER_LEVEL: f32 = -0.35;
pub const MAX_UNDO: usize = 16;

#[derive(Default, Args)]
pub struct Options {
    pub seed: u64,
    #[live]
    pub paused: bool,
    #[restart]
    pub restart: bool,
}

#[derive(Default, Resource)]
pub struct SaveContract {
    pub version: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum Tool {
    #[default]
    Building,
    Wall,
    Fence,
    Path,
    Raise,
    Lower,
    Foliage,
    Erase,
}

impl Tool {
    pub fn as_str(self) -> &'static str {
        match self {
            Tool::Building => "building",
            Tool::Wall => "wall",
            Tool::Fence => "fence",
            Tool::Path => "path",
            Tool::Raise => "raise",
            Tool::Lower => "lower",
            Tool::Foliage => "foliage",
            Tool::Erase => "erase",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "building" => Some(Tool::Building),
            "wall" => Some(Tool::Wall),
            "fence" => Some(Tool::Fence),
            "path" => Some(Tool::Path),
            "raise" => Some(Tool::Raise),
            "lower" => Some(Tool::Lower),
            "foliage" => Some(Tool::Foliage),
            "erase" => Some(Tool::Erase),
            _ => None,
        }
    }

    pub fn brush_radius(self) -> f32 {
        match self {
            Tool::Building => 2.1,
            Tool::Wall => 0.9,
            Tool::Fence => 0.75,
            Tool::Path => 1.25,
            Tool::Raise | Tool::Lower => 3.4,
            Tool::Foliage => 1.6,
            Tool::Erase => 1.5,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Building => "Hold on land to raise a cottage · drag to stretch",
            Tool::Wall => "Hold & drag to draw stone walls · crosses paths as arches",
            Tool::Fence => "Hold & drag to build wooden fences · crosses paths as gates",
            Tool::Path => "Hold & drag to paint cobblestone paths · adds doors & arches",
            Tool::Raise => "Hold on land to sculpt rolling hills · structures adapt",
            Tool::Lower => "Hold on land to carve valleys and shimmering ponds",
            Tool::Foliage => "Tap for shrubs & wildflowers · hold to grow tall trees",
            Tool::Erase => "Click or drag to clear structures, paths, or trees",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum MaterialKind {
    #[default]
    Plaster,
    Stone,
    Brick,
    MossStone,
}

impl MaterialKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MaterialKind::Plaster => "plaster",
            MaterialKind::Stone => "stone",
            MaterialKind::Brick => "brick",
            MaterialKind::MossStone => "moss",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "plaster" => Some(MaterialKind::Plaster),
            "stone" => Some(MaterialKind::Stone),
            "brick" => Some(MaterialKind::Brick),
            "moss" | "moss_stone" => Some(MaterialKind::MossStone),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum RoofTint {
    #[default]
    Terracotta,
    Slate,
    Sage,
    Honey,
}

impl RoofTint {
    pub fn as_str(self) -> &'static str {
        match self {
            RoofTint::Terracotta => "terracotta",
            RoofTint::Slate => "slate",
            RoofTint::Sage => "sage",
            RoofTint::Honey => "honey",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "terracotta" => Some(RoofTint::Terracotta),
            "slate" => Some(RoofTint::Slate),
            "sage" => Some(RoofTint::Sage),
            "honey" => Some(RoofTint::Honey),
            _ => None,
        }
    }

    /// Linear RGB tint applied over the neutral scalloped shingle texture.
    pub fn linear_rgb(self) -> [f32; 3] {
        match self {
            RoofTint::Terracotta => [0.68, 0.20, 0.13],
            RoofTint::Slate => [0.22, 0.29, 0.40],
            RoofTint::Sage => [0.23, 0.41, 0.25],
            RoofTint::Honey => [0.72, 0.50, 0.18],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum TimeOfDay {
    Morning,
    #[default]
    GoldenHour,
    Sunset,
    Twilight,
}

impl TimeOfDay {
    pub fn as_str(self) -> &'static str {
        match self {
            TimeOfDay::Morning => "morning",
            TimeOfDay::GoldenHour => "golden",
            TimeOfDay::Sunset => "sunset",
            TimeOfDay::Twilight => "twilight",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "morning" => Some(TimeOfDay::Morning),
            "golden" => Some(TimeOfDay::GoldenHour),
            "sunset" => Some(TimeOfDay::Sunset),
            "twilight" => Some(TimeOfDay::Twilight),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            TimeOfDay::Morning => TimeOfDay::GoldenHour,
            TimeOfDay::GoldenHour => TimeOfDay::Sunset,
            TimeOfDay::Sunset => TimeOfDay::Twilight,
            TimeOfDay::Twilight => TimeOfDay::Morning,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TimeOfDay::Morning => "Morning",
            TimeOfDay::GoldenHour => "Golden Hour",
            TimeOfDay::Sunset => "Sunset",
            TimeOfDay::Twilight => "Twilight",
        }
    }

    /// Normalized direction from origin toward the sun.
    pub fn sun_pos(self) -> Vec3 {
        match self {
            TimeOfDay::Morning => Vec3::new(16.0, 22.0, 12.0),
            TimeOfDay::GoldenHour => Vec3::new(-18.0, 14.5, 13.0),
            TimeOfDay::Sunset => Vec3::new(-24.0, 7.2, 10.0),
            TimeOfDay::Twilight => Vec3::new(-14.0, 16.0, -14.0),
        }
    }

    pub fn window_glow(self) -> f32 {
        match self {
            TimeOfDay::Morning => 0.35,
            TimeOfDay::GoldenHour => 1.15,
            TimeOfDay::Sunset => 2.1,
            TimeOfDay::Twilight => 3.4,
        }
    }

    pub fn mode_id(self) -> f32 {
        match self {
            TimeOfDay::Morning => 0.0,
            TimeOfDay::GoldenHour => 1.0,
            TimeOfDay::Sunset => 2.0,
            TimeOfDay::Twilight => 3.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct Building {
    pub id: u32,
    pub x: f32,
    pub z: f32,
    pub half_w: f32,
    pub half_d: f32,
    pub height: f32,
    pub base_y: f32,
    pub yaw: f32,
    pub round: bool,
    pub material: MaterialKind,
    pub roof: RoofTint,
    pub roof_pitch: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct WallChain {
    pub id: u32,
    pub points: Vec<[f32; 2]>,
    pub height: f32,
    pub material: MaterialKind,
    pub is_fence: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum TreeKind {
    #[default]
    Oak,
    Birch,
    Cypress,
    Bush,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct Tree {
    pub id: u32,
    pub x: f32,
    pub z: f32,
    pub scale: f32,
    pub kind: TreeKind,
    pub seed: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct TerrainField {
    pub heights: Vec<f32>,
    pub paths: Vec<f32>,
    pub clear: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct GladeSnapshot {
    pub heights: Vec<f32>,
    pub paths: Vec<f32>,
    pub buildings: Vec<Building>,
    pub walls: Vec<WallChain>,
    pub trees: Vec<Tree>,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct ActiveBrush {
    pub active: bool,
    pub pointer_id: u64,
    pub target_id: u32,
    pub anchor_xz: [f32; 2],
    pub anchor_y: f32,
    pub last_xz: [f32; 2],
    pub hold_s: f32,
    pub hover_valid: bool,
    pub hover_xz: [f32; 2],
    pub hover_y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Resource)]
pub struct GladeState {
    pub terrain: TerrainField,
    pub buildings: Vec<Building>,
    pub walls: Vec<WallChain>,
    pub trees: Vec<Tree>,
    pub tool: Tool,
    pub material: MaterialKind,
    pub roof: RoofTint,
    pub round_building: bool,
    pub time_of_day: TimeOfDay,
    pub brush: ActiveBrush,
    pub undo_stack: Vec<GladeSnapshot>,
    pub redo_stack: Vec<GladeSnapshot>,
    pub terrain_rev: u64,
    pub structure_rev: u64,
    pub foliage_rev: u64,
    pub next_id: u32,
    pub arch_count: u32,
    pub door_count: u32,
    pub turret_count: u32,
}

impl GladeState {
    pub fn alloc_id(&mut self) -> u32 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }

    pub fn push_undo(&mut self) {
        let snap = GladeSnapshot {
            heights: self.terrain.heights.clone(),
            paths: self.terrain.paths.clone(),
            buildings: self.buildings.clone(),
            walls: self.walls.clone(),
            trees: self.trees.clone(),
        };
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let curr = GladeSnapshot {
            heights: self.terrain.heights.clone(),
            paths: self.terrain.paths.clone(),
            buildings: self.buildings.clone(),
            walls: self.walls.clone(),
            trees: self.trees.clone(),
        };
        self.redo_stack.push(curr);
        self.apply_snapshot(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let curr = GladeSnapshot {
            heights: self.terrain.heights.clone(),
            paths: self.terrain.paths.clone(),
            buildings: self.buildings.clone(),
            walls: self.walls.clone(),
            trees: self.trees.clone(),
        };
        self.undo_stack.push(curr);
        self.apply_snapshot(next);
        true
    }

    fn apply_snapshot(&mut self, snap: GladeSnapshot) {
        self.terrain.heights = snap.heights;
        self.terrain.paths = snap.paths;
        self.buildings = snap.buildings;
        self.walls = snap.walls;
        self.trees = snap.trees;
        self.terrain_rev += 1;
        self.structure_rev += 1;
        self.foliage_rev += 1;
    }
}

#[derive(Clone, Debug, PartialEq, Resource)]
pub struct OrbitCamera {
    pub target_x: f32,
    pub target_y: f32,
    pub target_z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub dragging_orbit: bool,
    pub last_pinch_dist: f32,
    pub last_two_center: [f32; 2],
    pub two_finger_active: bool,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target_x: -0.4,
            target_y: 1.55,
            target_z: 0.4,
            yaw: 0.56,
            pitch: 0.30,
            distance: 19.8,
            dragging_orbit: false,
            last_pinch_dist: 0.0,
            last_two_center: [0.0, 0.0],
            two_finger_active: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct GladeHud {
    pub tool: String,
    pub material: String,
    pub roof: String,
    pub round: bool,
    pub time_of_day: String,
    pub time_label: String,
    pub buildings: u32,
    pub walls: u32,
    pub fences: u32,
    pub trees: u32,
    pub arches: u32,
    pub doors: u32,
    pub can_undo: bool,
    pub can_redo: bool,
    pub brush_height: f32,
    pub hint: String,
}

/// Presentation-only render frame data read by render hooks; never saved or hashed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Presentation)]
pub struct GladeRenderData {
    pub wind_time: f32,
    pub wind_strength: f32,
    pub time_mode: f32,
    pub cloud_coverage: f32,
    pub brush_x: f32,
    pub brush_z: f32,
    pub brush_radius: f32,
    pub brush_active: f32,
    pub terrain_rev: u64,
}
