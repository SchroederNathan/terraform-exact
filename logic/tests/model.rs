use exact_game::{Mesh, Sim};
use terraform_exact_logic::{GladeState, Options, TerraformExact};

fn start() -> Sim<TerraformExact> {
    exact_game::sim_with_art!(Options::default()).unwrap()
}

#[test]
fn starter_glade_saves_and_restores_byte_identically() {
    let mut game = start();
    assert_eq!(
        *game.get::<Mesh>("terrain").unwrap(),
        Mesh::asset("terrain.model")
    );
    assert!(game.world().model("terrain.model").is_some());
    assert!(game.world().resource::<GladeState>().terrain.heights.len() > 0);
    game.hold("KeyD", 300.0);
    game.run(200.0);
    let saved = game.save().unwrap();
    game.run(300.0);

    let mut restored = start();
    restored.restore(&saved).unwrap();
    restored.run(300.0);
    assert_eq!(restored.world().hash(), game.world().hash());
    assert_eq!(restored.save().unwrap(), game.save().unwrap());
}
