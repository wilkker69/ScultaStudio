@echo off
setlocal
set "STUDIO=%~dp0..\..\target\release\sculta-studio.exe"
if not exist "%STUDIO%" (
  echo Compile na raiz com cargo build --locked --release
  pause
  exit /b 1
)
start "Lua de Iris" "%STUDIO%" --open "%~dp0LuaDeIris.glb" --vfx "%~dp0LuaDeIris.scultafx" --workspace VFX --play --no-grid
