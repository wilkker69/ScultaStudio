# Inside Sculta Studio

[Quick start](../README.md#quick-start) · [Recommended skills](SKILLS.md) · [Support](../SUPPORT.md)

These views come from the Windows desktop editor. Labels in bold match the Portuguese controls in the images. Select any screenshot for the original size.

[Materials](#materials) · [UV editing](#uv-editing) · [Animation](#animation) · [VFX timeline](#vfx-timeline) · [Node graph](#node-graph)

## Materials

[![Materials workspace showing a cottage and the three PBR maps in the inspector](art/studio.png)](art/studio.png)

Open **Materiais**. The Outliner on the left lists the cottage's 1,022 objects. Select one to see its geometry and material on the right. The small sphere gives a quick preview. Use the central viewport to judge how the material looks on the actual surface.

## UV editing

[![Roof islands and UV checker in the low-poly cottage](art/unwrap.png)](art/unwrap.png)

In **UV Editing**, select a mesh and choose **UV Checker** in the viewport. The roof of this low-poly model has 640 islands. The panel reports the selected mesh, so the rest of the atlas appears empty. Check the UV layout before using **Pack Ilhas** or **Exportar Guias UV**.

## Animation

[![The winch in an exploded view at 3.48 seconds](art/exploded.png)](art/exploded.png)

Open **Animação** and use the clip selector above the tracks. Drag the playhead to inspect a single pose. Here the winch is partway through a seven-second exploded view. The Inspector shows the selected object's transform at that instant.

## VFX timeline

[![The five VFX tracks in the Lua de Íris demo](art/vfx.png)](art/vfx.png)

Run [Lua de Íris](../demos/LuaDeIris/README.md) to try this view. The library is on the left, the effect properties are on the right and the tracks are below the viewport. In **Na cena**, click the eye to hide a layer temporarily. Use **… → Remover** to remove it from the scene. Save a separate `.scultafx` file to keep your changes.

## Node graph

[![The node graph shows Spawn, Initialize, Update and Render groups](art/nodes.png)](art/nodes.png)

Click **Grafo de Nós VFX** next to **VFX Timeline**, then **Enquadrar**. Follow the connections from left to right through spawn, initialization, updates and rendering. The gradient and float curve feed the particle output on the right.

## Controls at a glance

| Key | Action |
| --- | --- |
| Ctrl+K | Search commands. Choose one with the arrow keys and press Enter. |
| F / Home | Frame the selection or reset the camera. |
| Ctrl or Shift + click | Toggle an object in the selection. |
| G / R / S | Move, rotate or scale. Press X, Y or Z during a transform to constrain the axis. |
| Esc | Cancel the current transform, then clear the selection. |
| Z / V | Toggle wireframe or the grid outside a transform. |
| Space | Play or pause the active animation clip. |
| Ctrl+Z / Ctrl+Y | Undo or redo in the active workspace. VFX has its own history. |

## Files and exports

- Open GLB, glTF or OBJ from **Arquivo**. Keep external textures, binary buffers and material files alongside the model in their expected locations.
- Set `SCULTA_WORKSPACE` before launching to choose an asset directory. Use one subfolder per project.
- Save editable effects in `.scultafx`. Exporting VFX as a GLB bakes the geometry at one instant.
- Export a PNG sequence for compositing or install FFmpeg for MP4. The studio backdrop and contact shadow are viewport aids and can differ from the exported scene.

The [Portuguese guide](GUIA.md) includes more setup examples.
