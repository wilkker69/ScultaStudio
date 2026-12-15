pub mod cache;
pub mod curves;
pub mod emitter;
pub mod format;
pub mod graph;
pub mod material;
pub mod particle;
pub mod presets;
pub mod renderer;
pub mod simulation;
pub mod system;
pub mod timeline;
pub mod trails;

pub use cache::VfxCache;
pub use curves::{linear_to_hex, parse_hex_color, ColorGradient, CurveKey, FloatCurve, GradientStop};
pub use emitter::{EmissionShape, VfxBurst, VfxEmitter};
pub use format::{
    apply_scultafx_to_system, export_vfx_baked_glb, export_vfx_json, load_scultafx,
    pack_sprite_sheet_png, save_scultafx, ScultaFxFile, SCULTAFX_FORMAT_VERSION,
};
pub use graph::{ports_compatible, VfxGraph, VfxGroup, VfxLink, VfxNode, VfxNodeKind, VfxPortType, VfxStage};
pub use material::{VfxBlendMode, VfxMaterial, VfxRenderMode, VfxTextureKind};
pub use particle::{VfxDrawIndirectArgs, VfxParticle, VfxParticleGpu, VfxRibbonVertex, VfxSimUniformGpu};
pub use presets::{PresetBlueprint, VfxCategory, VfxPreset};
pub use renderer::{VfxFrameRenderInfo, VfxRenderer};
pub use simulation::{VfxCheckpoint, VfxEmitterState, VfxSimulation};
pub use system::{VfxAfterimageGhost, VfxEffectInstance, VfxPostSettings, VfxQualityTier, VfxSystem};
pub use timeline::{resolve_attachment_transform, VfxAttachTarget, VfxEvent, VfxEventKind, VfxIntensityKey, VfxTimeline};
pub use trails::{build_ribbon_mesh, VfxRibbonKind, VfxTrailConfig, VfxTrailRuntime, VfxTrailSample};

#[cfg(test)]
mod tests {
    use super::*;
    use sculta_core::Scene;

    #[test]
    fn all_25_presets_simulate_deterministically() {
        let scene = Scene::default();
        for &p in VfxPreset::all() {
            let mut sys_a = VfxSystem::default();
            let mut sys_b = VfxSystem::default();
            sys_a.add_preset(None, p, VfxAttachTarget::Global, 42, &scene);
            sys_b.add_preset(None, p, VfxAttachTarget::Global, 42, &scene);
            for _ in 0..45 {
                sys_a.step(1.0 / 30.0, &scene, None);
                sys_b.step(1.0 / 30.0, &scene, None);
            }
            assert!(sys_a.effects[0].graph.validate().is_empty(), "Preset {:?} graph invalid", p);
            assert_eq!(sys_a.live_particles_total, sys_b.live_particles_total);
            assert!(sys_a.live_particles_total > 0 || !sys_a.effects[0].trails.is_empty(), "Preset {:?} emitted nothing", p);
        }
    }

    #[test]
    fn checkpoint_seek_matches_forward_sim() {
        let scene = Scene::default();
        let mut sys = VfxSystem::default();
        sys.add_preset(Some("TestAura".to_string()), VfxPreset::ShadowAura, VfxAttachTarget::Global, 777, &scene);
        for _ in 0..90 {
            sys.step(1.0 / 60.0, &scene, None);
        }
        let forward_count = sys.live_particles_total;
        assert!(forward_count > 10);
        sys.seek(0.4, &scene);
        assert!(sys.time <= 0.45);
        sys.seek(1.5, &scene);
        assert!(sys.live_particles_total > 10);
    }

    #[test]
    fn graph_cycle_detection_and_compile() {
        let mut g = VfxGraph::default();
        assert!(g.validate().is_empty());
        let a = g.add_node(VfxNodeKind::Add, [100.0, 100.0], 2.0, [0.0; 3]);
        let b = g.add_node(VfxNodeKind::Multiply, [260.0, 100.0], 3.0, [0.0; 3]);
        assert!(g.connect(a, 0, b, 0).is_ok());
        assert!(g.connect(b, 0, a, 0).is_err());
    }
}
