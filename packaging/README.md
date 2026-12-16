# Windows installer

Use Windows x64, Python 3.10 or newer, the stable Rust MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. From the repository root run

```powershell
python packaging/build.py
```

The script downloads WiX 3.14.1 into the ignored build directory, verifies its archive hash, builds the locked release binary and collects dependency notices including the font license files and additional SPDX license texts. It writes the unsigned MSI and its SHA-256 file to `target/packaging`. The release tag must match the workspace version, prefixed with `v`.

The package installs under `%LOCALAPPDATA%\Sculta Studio`. The two Start menu shortcuts launch the editor and Lua de Íris. Use Windows Settings → Apps → Installed apps to uninstall. Save custom projects outside the installation folder.

For [MCP](../mcp/README.md), set `SCULTA_STUDIO_BIN` to the installed executable. If needed, point `FORMA_WASM_PATH` to the runtime installed by npm under `mcp/node_modules/forma-3d/wasm/forma.wasm` before starting Studio.
