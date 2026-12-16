<h1 align="center">Sculta Studio</h1>

<p align="center">A native 3D editor for Windows. Inspect a mesh, export UV guides, animate a scene and preview particle effects in real time.</p>

<p align="center">
  <a href="https://github.com/wilkker69/ScultaStudio/releases/download/v0.1.0/ScultaStudio-0.1.0-win64.msi"><b>Download for Windows x64</b></a> ·
  <a href="#quick-start"><b>Quick start</b></a> ·
  <a href="docs/TOUR.md">Interface tour</a> ·
  <a href="#results">Results</a> ·
  <a href="docs/SKILLS.md">Recommended skills</a> ·
  <a href="SUPPORT.md">Support</a> ·
  <a href="README.pt-BR.md">Português</a>
</p>

[![Sculta Studio Materials workspace with the cottage, object list and PBR maps](docs/art/studio.png)](docs/art/studio.png)

**Materials** · Select a mesh in the Outliner, orbit the model and inspect its albedo, normal and packed ORM maps. The screenshots show the current Portuguese interface.

| Animation | VFX graph |
| :--- | :--- |
| [![Exploded winch assembly with animation channels](docs/art/exploded.png)](docs/art/exploded.png) | [![Lua de Íris with the emitter graph open](docs/art/nodes.png)](docs/art/nodes.png) |
| Scrub a clip and inspect a selected part as the assembly separates. | Follow a particle from spawn to render while the effect runs in the viewport. |

[Explore all five views at full size →](docs/TOUR.md)

## Quick start

[![Windows and MCP tests](https://github.com/wilkker69/ScultaStudio/actions/workflows/checks.yml/badge.svg)](https://github.com/wilkker69/ScultaStudio/actions/workflows/checks.yml)
![Windows x64](https://img.shields.io/badge/Windows-x64-344560)
![Rust and wgpu](https://img.shields.io/badge/Rust-wgpu-e98033)
[![Source available](https://img.shields.io/badge/license-source%20available-795441)](LICENSE)

### Install on Windows

[Download the 64-bit MSI](https://github.com/wilkker69/ScultaStudio/releases/download/v0.1.0/ScultaStudio-0.1.0-win64.msi) · [Release notes and checksum](https://github.com/wilkker69/ScultaStudio/releases/tag/v0.1.0)

Run the installer, then open **Sculta Studio** from the Start menu. Choose **Sculta Studio - Lua de Iris** for the animated demo. The installer runs per user and is currently unsigned, so Windows may show a warning. The optional MCP server, Forma runtime and FFmpeg are separate.

### Build from source

Build from source with Git, stable Rust, the Visual Studio C++ Build Tools and the Windows SDK. Use a graphics driver that supports DirectX 12 or Vulkan. Run these commands in PowerShell.

```powershell
git clone https://github.com/wilkker69/ScultaStudio.git
cd ScultaStudio
cargo build --locked --release
.\demos\LuaDeIris\Abrir.cmd
```

**Try this first** · In the VFX library, look under **Na cena** and click the eye beside **Fogo lunar I**. Watch the sparks disappear while the animated mesh keeps moving. Toggle the eye again to bring them back.

To open your own GLB, glTF or OBJ, run `.\target\release\sculta-studio.exe --no-auto-load` and choose **Arquivo**. Press `Ctrl+K` to find commands, `F` to frame a selection and `Esc` to clear it.

## Results

Two versions of the same cottage, rendered from the same angle. Compare the shape of the roof tiles, the grain of the timber and the exposed rock. Both the geometry and the materials change between versions.

| Low poly · 9,538 triangles | Textured PBR · 33,932 triangles |
| :---: | :---: |
| [![Cottage with flat colors and faceted trees](docs/art/cottage-low.png)](docs/art/cottage-low.png) | [![Cottage with textured roof tiles, plaster and timber](docs/art/cottage-pbr.png)](docs/art/cottage-pbr.png) |

These are project renders made with an external rendering script. The [Lua de Íris demo](demos/LuaDeIris/README.md) includes the model, VFX and generation scripts. The cottage, winch and Saturn Cow are gallery examples only.

## Recommended skills

Skills are optional instructions for a compatible AI agent. The editor runs independently. The [skills guide](docs/SKILLS.md) pairs each recommendation with a sample prompt, the tools it needs and a result you can inspect.

| Task | Skill | Example |
| --- | --- | --- |
| Match a model to a reference | [`reference-modeling`](docs/SKILLS.md#reference-modeling) | Check the silhouette and proportions of Saturn Cow. |
| Paint an existing UV layout | [`uv-guided-texturing`](docs/SKILLS.md#uv-guided-texturing) | Compare the cottage's albedo, normal and ORM maps. |
| Plan the timing of an effect | [`stylized-niagara-vfx`](docs/SKILLS.md#stylized-niagara-vfx) | Study the layers in Lua de Íris. Niagara authoring requires Unreal Engine. |

[![Saturn Cow, from the UV guide through painted textures to the final model](docs/art/saturn-atlas.png)](docs/SKILLS.md#reference-modeling)

*Saturn Cow · UV guide, painted atlas and finished render. The model combines a reference study with UV-guided painting.*

## Guides and support

- [Interface tour](docs/TOUR.md) · controls, workspace names and shortcuts
- [Connect an agent](mcp/README.md) · local MCP setup and window selection
- [Get help](SUPPORT.md) · troubleshooting, bug reports and feature requests
- [Architecture and tests](docs/ARQUITETURA.md) · Rust crates and benchmark reports in Portuguese
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Report privately](https://github.com/wilkker69/ScultaStudio/security/advisories/new)

## Licensing

You can study, use and modify the editor under the [Studio license](LICENSE). It prohibits selling the editor and requires free public access to the corresponding source when you redistribute it. You can sell your own creations made with the editor.

The [separate MCP server](mcp/NOTICE.md) is licensed under [GPL-3.0-or-later](mcp/LICENSE). Dependencies retain their own licenses. Sculta Studio is an independent project with optional support for the [Forma engine, now Sculta](https://github.com/wrong-nebula/sculta).
