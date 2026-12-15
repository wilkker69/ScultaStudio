# Recommended skills

[Studio](../README.md) · [Interface tour](TOUR.md) · [Connect an agent](../mcp/README.md)

A skill gives an AI agent a workflow. Sculta Studio opens the resulting 3D files and lets you check them from other angles. For direct interaction with a Studio window, connect the optional MCP server.

## Getting started

1. Pick one workflow below. Open its source, review the instructions, scripts and [upstream credits](https://github.com/yorusd1/yoruskills/blob/main/SOURCES.md).
2. In an agent that supports GitHub skill installation, ask it to install just that folder. For example, `Install skills/uv-guided-texturing from yorusd1/yoruskills.`
3. Attach your own reference or model. Adapt the prompt and choose an output directory. Keep the source model unchanged.
4. Review the result in Studio. Check the back and sides as well as the view used to build it.

These are third-party recommendations. They are not bundled with Studio. The prompts below are starting points. Each example explains which parts of the workflow the artwork demonstrates.

## Reference modeling

[Open reference-modeling ↗](https://github.com/yorusd1/yoruskills/tree/main/skills/reference-modeling) · Requires a compatible agent and Blender for the supplied modeling helpers.

**Saturn Cow** combines the round silhouette of a planet with a cow's head, a tilted ring and two feet. The ring looks thin from the front, so a front view alone can hide errors in its thickness or distance from the body.

[![Saturn Cow UV guide, painted atlas and rendered result](art/saturn-atlas.png)](art/saturn-atlas.png)

The project used the skill's helpers in Blender to check 11 main parts. The silhouette intersection over union was **0.961** in the reference view. That measures the overlap of two outlines in one image. The unseen side still required artistic judgment. The texture work shown in the middle panel came later.

### Try it

> Use `$reference-modeling` to block out the subject in my reference. Match the camera before refining the silhouette. Keep the main shapes separate and note where you estimated depth. Export a GLB, then show the front, side and rear views in Studio.

**Check in Studio** · Choose **Modelagem**, frame a part with `F` and switch between solid and wireframe using `Z`. Look for gaps and thin shapes that disappear as you orbit.

## UV-guided texturing

[Open uv-guided-texturing ↗](https://github.com/yorusd1/yoruskills/tree/main/skills/uv-guided-texturing) · Requires a UV-mapped model, guide generation and an image tool that can follow the supplied layout.

**Floating cottage** uses a 4,096 × 4,096 atlas. Its PBR project report recorded 7,032 islands, roughly 10 pixels of padding and no detected UV overlap. The render below shows the painted version next to the simpler vertex-colored model.

| Vertex colors | Painted material |
| :---: | :---: |
| [![Flat cottage render](art/cottage-low.png)](art/cottage-low.png) | [![PBR cottage render](art/cottage-pbr.png)](art/cottage-pbr.png) |

[![Cottage albedo, tangent-space normal and ORM maps](art/cottage-maps.png)](art/cottage-maps.png)

From left to right, the maps store **albedo**, **tangent-space normals** and **ORM**. In the ORM image, red stores occlusion, green stores roughness and blue stores metallic values. The cottage workflow combined Sculta geometry with external packing, image generation and map processing.

### Try it

> Use `$uv-guided-texturing` on my UV-mapped GLB. Preserve island positions and padding. Give the roof a warm clay finish, the wood subtle grain and the stone matte edges. Deliver albedo, OpenGL normal and packed ORM maps. Show me the roof and two close views of the seams under neutral light.

**Check in Studio** · In **UV Editing**, select the mesh and check for overlap. In **Materiais**, verify that all three maps are present. Rotate the camera to see whether highlights follow the intended surface detail.

## Stylized Niagara VFX

[Open stylized-niagara-vfx ↗](https://github.com/yorusd1/yoruskills/tree/main/skills/stylized-niagara-vfx) · The skill targets Unreal Engine Niagara. Its timing and layer planning can also inform a Studio effect.

**Lua de Íris** is a native Studio example for studying layers. The included GLB contains the animated geometry and the `.scultafx` file adds five editable effects. This example was built with the Studio workflow, independently of the Niagara skill.

[![Lua de Íris and its five local effect tracks](art/vfx.png)](art/vfx.png)

### Try it

> Use `$stylized-niagara-vfx` to plan an original six-second loop from my concept. Separate the main motion, glow, drifting particles and fade. Give each layer a start time, peak, end and color. Return a timing sheet I can reproduce with Sculta Studio's VFX controls.

**Check in Studio** · [Open the bundled demo](../demos/LuaDeIris/README.md). Toggle one layer at a time under **Na cena**, scrub the timeline, then inspect **Grafo de Nós VFX**. The planning exercise does not import a Niagara system into Studio.

## Share a result

[Suggest a gallery example](https://github.com/wilkker69/ScultaStudio/issues/new?template=feature.yml). Include the skill link, a short prompt, the tools used and one review image you have permission to share. Label generated imagery, external renders and Studio screenshots separately.
