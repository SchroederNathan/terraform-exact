use exact_game::{InputEvent, PointerPhase, Sim, Vec2};
use terraform_exact_logic::{GladeState, Options, TerraformExact, Tool, WATER_LEVEL};

fn start() -> Sim<TerraformExact> {
    let mut sim = exact_game::sim_with_art!(Options::default()).unwrap();
    sim.viewport(1280.0, 720.0);
    sim.run(50.0);
    sim
}

#[test]
fn holding_raise_and_lower_sculpts_terrain_and_undo_reverts() {
    let mut sim = start();
    sim.post("tool raise");
    sim.run(50.0);
    assert_eq!(sim.world().resource::<GladeState>().tool, Tool::Raise);

    let before_h = sim.world().resource::<GladeState>().terrain.height_at(0.0, 0.0);
    let center = Vec2::new(640.0, 360.0);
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

    let after_h = sim.world().resource::<GladeState>().terrain.height_at(0.0, 0.0);
    assert!(
        after_h > before_h + 0.35,
        "expected hold-raise to lift terrain: before={before_h}, after={after_h}"
    );

    sim.post("undo");
    sim.run(50.0);
    let undone_h = sim.world().resource::<GladeState>().terrain.height_at(0.0, 0.0);
    assert!(
        (undone_h - before_h).abs() < 1e-4,
        "expected undo to restore height: before={before_h}, undone={undone_h}"
    );

    // Lower below water level creates a pond basin and clears grass there.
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
    let lowered_h = sim.world().resource::<GladeState>().terrain.height_at(0.0, 0.0);
    assert!(
        lowered_h < WATER_LEVEL,
        "expected hold-lower to carve pond below water: {lowered_h}"
    );
    let clear = sim.world().resource::<GladeState>().terrain.clear_at(0.0, 0.0);
    assert!(clear < 0.05, "expected pond floor to clear grass: {clear}");
}

#[test]
fn starter_pond_and_path_clear_grass_mask() {
    let sim = start();
    let g = sim.world().resource::<GladeState>();
    let pond_h = g.terrain.height_at(5.2, 4.4);
    assert!(
        pond_h < WATER_LEVEL,
        "starter pond should dip below water level: {pond_h}"
    );
    assert!(g.terrain.clear_at(5.2, 4.4) < 0.05);
    assert!(g.terrain.path_at(1.2, 1.8) > 0.6);
    assert!(g.terrain.clear_at(1.2, 1.8) < 0.3);
}
