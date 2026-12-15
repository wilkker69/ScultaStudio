# Lua de Íris

[Voltar ao Studio](../../README.md) · [Guia do editor](../../docs/GUIA.md)

![Render do modelo com iluminação da demo](Capa.png)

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
