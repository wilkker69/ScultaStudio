# Lua de Íris

[Quick start](../../README.md#quick-start) · [VFX controls](../../docs/TOUR.md#vfx-timeline) · [Português](#lua-de-íris-em-português)

[![Lua de Íris running in Sculta Studio with five editable effects](../../docs/art/vfx.png)](../../docs/art/vfx.png)

After building Studio in release mode, run [Abrir.cmd](Abrir.cmd). The six-second loop pairs [animated geometry](LuaDeIris.glb) with [five editable effects](LuaDeIris.scultafx). Under **Na cena**, hide one layer at a time to see what each contributes. The emitters use world coordinates, so reposition them too if you move the model.

| Concept art | External render |
| :---: | :---: |
| [![Original image concept](Conceito.png)](Conceito.png) | [![Render by Cinema.py](Capa.png)](Capa.png) |

The concept was generated with ChatGPT. [Lua.py](Lua.py) builds the GLB and effects with NumPy and SciPy. [Cinema.py](Cinema.py) renders the geometry with its own camera and lighting using ModernGL, without the additional Studio emitters. The ready-to-run files are included. The [regeneration commands](#regenerar-a-demo) overwrite the generated files and require Python, NumPy, SciPy, ModernGL, FFmpeg and OpenGL 3.3.

---

# Lua de Íris em português

[Voltar ao Studio](../../README.md) · [Guia do editor](../../docs/GUIA.md)

[Ver o render externo](Capa.png)

Após compilar o Studio em release, execute [Abrir.cmd](Abrir.cmd). O ciclo de seis segundos combina três chamas, filamentos, reflexos móveis e pétalas.

| Arquivo | Função |
| --- | --- |
| [Conceito.png](Conceito.png) | Ilustração criada com o gerador de imagens do ChatGPT |
| [LuaDeIris.glb](LuaDeIris.glb) | Geometria original e clipe Maré lunar |
| [LuaDeIris.scultafx](LuaDeIris.scultafx) | Brilhos e partículas editáveis no Studio |
| [Lua.py](Lua.py) | Geração do GLB e dos efeitos com NumPy e SciPy |
| [Cinema.py](Cinema.py) | Render separado com ModernGL e FFmpeg |

Os emissores usam coordenadas globais. Se mover o modelo, ajuste também os emissores. A capa é um render de Cinema.py com câmera e iluminação próprias e sem os emissores adicionais do Studio.

## Regenerar a demo

Os arquivos prontos já vêm no repositório. Execute os comandos abaixo apenas para modificar ou reproduzir a demo. Eles substituem os arquivos gerados na pasta atual. Use um ambiente Python com NumPy, SciPy e ModernGL. A renderização requer FFmpeg no PATH e um contexto OpenGL 3.3 disponível.

```powershell
cd demos\LuaDeIris
python Lua.py
python Cinema.py still
python Cinema.py
```
