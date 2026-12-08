use exact_game::{InputEvent, PointerPhase, Sim, Vec2};
use terraform_exact_logic::architecture::build_structures_model;
use terraform_exact_logic::foliage::build_foliage_model;
use terraform_exact_logic::reformation::reform_glade;
use terraform_exact_logic::{GladeState, Options, TerraformExact, Tool, TreeKind, WATER_LEVEL};

fn start() -> Sim<TerraformExact> {
    let mut sim = exact_game::sim_with_art!(Options::default()).unwrap();
    sim.viewport(1280.0, 720.0);
    sim.run(50.0);
    sim
}

#[test]
fn holding_raise_and_lower_sculpts_terrain_and_undo_reverts() {
    let mut sim = start();
    sim.post("clear");
    sim.run(50.0);
    sim.post("tool raise");
    sim.run(50.0);
    assert_eq!(sim.world().resource::<GladeState>().tool, Tool::Raise);

    let center = Vec2::new(640.0, 440.0);
    sim.input(InputEvent::Pointer {
        id: 1,
        phase: PointerPhase::Down,
        x: center.x,
        y: center.y,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);
    let [hx, hz] = sim.world().resource::<GladeState>().brush.anchor_xz;
    let before_h = 0.15_f32;
    sim.run(700.0);
    sim.input(InputEvent::Pointer {
        id: 1,
        phase: PointerPhase::Up,
        x: center.x,
        y: center.y,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);

    let after_h = sim.world().resource::<GladeState>().terrain.height_at(hx, hz);
    assert!(
        after_h > before_h + 0.35,
        "expected hold-raise to lift terrain: before={before_h}, after={after_h}"
    );

    sim.post("undo");
    sim.run(50.0);
    let undone_h = sim.world().resource::<GladeState>().terrain.height_at(hx, hz);
    assert!(
        (undone_h - before_h).abs() < 1e-4,
        "expected undo to restore height: before={before_h}, undone={undone_h}"
    );

    sim.post("tool lower");
    sim.run(50.0);
    sim.input(InputEvent::Pointer {
        id: 2,
        phase: PointerPhase::Down,
        x: center.x,
        y: center.y,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(1200.0);
    sim.input(InputEvent::Pointer {
        id: 2,
        phase: PointerPhase::Up,
        x: center.x,
        y: center.y,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);
    let lowered_h = sim.world().resource::<GladeState>().terrain.height_at(hx, hz);
    assert!(
        lowered_h < WATER_LEVEL,
        "expected hold-lower to carve pond below water: {lowered_h}"
    );
    let clear = sim.world().resource::<GladeState>().terrain.clear_at(hx, hz);
    assert!(clear < 0.05, "expected pond floor to clear grass: {clear}");
}

#[test]
fn starter_glade_reforms_arches_gates_lean_to_roof_and_valid_model() {
    let sim = start();
    let g = sim.world().resource::<GladeState>();
    let reformed = reform_glade(&g);

    // Starter glade has 3 buildings, a stone wall crossing a path (archway) and fence crossing a path (garden gate).
    assert_eq!(reformed.buildings.len(), 3);
    assert!(
        reformed.arch_count >= 2,
        "expected vaulted stone archway + wooden garden gate where wall/fence cross paths, got {}",
        reformed.arch_count
    );
    assert!(
        reformed.door_count >= 2,
        "expected automatic doors on exterior cottages, got {}",
        reformed.door_count
    );

    // The lower brick wing (index 1) touching the taller plaster cottage (index 0) must reform into a lean-to roof!
    assert!(
        reformed.buildings[1].lean_to_face.is_some(),
        "expected attached lower wing to reform into a tucked lean-to roof against the taller cottage"
    );

    // The procedural PBR architecture model must validate cleanly with all textures and geometry!
    let model = build_structures_model(&g, &reformed).expect("reformed structures model");
    model.validate().expect("architecture model must pass Exact validation");

    // Starter glade foliage (oaks, birches, cypresses, bushes, pond lily pads & reeds) must validate cleanly!
    assert!(g.trees.len() >= 20, "expected lush starter grove, got {}", g.trees.len());
    let fol = build_foliage_model(&g).expect("starter foliage model");
    fol.validate().expect("foliage model must pass Exact validation");
}

#[test]
fn foliage_tool_grows_bush_to_tree_and_building_clears_colliding_tree() {
    let mut sim = start();
    sim.post("clear");
    sim.run(50.0);
    sim.post("tool foliage");
    sim.run(50.0);

    // Hold on center land to grow a bush into a full tree.
    sim.input(InputEvent::Pointer {
        id: 20,
        phase: PointerPhase::Down,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(800.0);
    sim.input(InputEvent::Pointer {
        id: 20,
        phase: PointerPhase::Up,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);

    {
        let g = sim.world().resource::<GladeState>();
        assert_eq!(g.trees.len(), 1);
        assert_ne!(
            g.trees[0].kind,
            TreeKind::Bush,
            "holding foliage should grow a bush into a tall tree"
        );
    }

    // Placing a building on the same spot clears the colliding tree automatically!
    sim.post("tool building");
    sim.run(50.0);
    sim.input(InputEvent::Pointer {
        id: 21,
        phase: PointerPhase::Down,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(200.0);
    sim.input(InputEvent::Pointer {
        id: 21,
        phase: PointerPhase::Up,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);

    let g = sim.world().resource::<GladeState>();
    assert_eq!(g.buildings.len(), 1);
    assert_eq!(
        g.trees.len(),
        0,
        "placing a building on a tree must automatically clear the colliding tree"
    );
}

#[test]
fn holding_building_on_land_grows_it_and_reforms_connected_neighbor() {
    let mut sim = start();
    sim.post("clear");
    sim.run(50.0);
    sim.post("tool building");
    sim.run(50.0);

    // Place a short first cottage by holding briefly at center.
    sim.input(InputEvent::Pointer {
        id: 10,
        phase: PointerPhase::Down,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(350.0);
    sim.input(InputEvent::Pointer {
        id: 10,
        phase: PointerPhase::Up,
        x: 640.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);

    let first_h = sim.world().resource::<GladeState>().buildings[0].height;
    assert!(first_h > 1.4, "holding building should raise it upward: {first_h}");

    // Place a taller second building right beside it by holding longer!
    sim.input(InputEvent::Pointer {
        id: 11,
        phase: PointerPhase::Down,
        x: 725.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 1,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(1500.0);
    sim.input(InputEvent::Pointer {
        id: 11,
        phase: PointerPhase::Up,
        x: 725.0,
        y: 360.0,
        dx: 0.0,
        dy: 0.0,
        buttons: 0,
        at_ms: sim.world().tick() as f64 * (1000.0 / 60.0),
        player: 0,
    });
    sim.run(50.0);

    let g = sim.world().resource::<GladeState>();
    assert_eq!(g.buildings.len(), 2);
    assert!(
        g.buildings[1].height > first_h + 1.5,
        "longer hold should create a significantly taller tower: first={first_h}, second={}",
        g.buildings[1].height
    );
    let reformed = reform_glade(&g);
    assert!(
        reformed.buildings[0].lean_to_face.is_some(),
        "as the adjacent build rises taller, the connected shorter cottage should automatically reform its roof into a lean-to!"
    );
}
