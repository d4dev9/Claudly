# claudly-core

Lee los JSONL de Claude Code y resume el uso por día, modelo y proyecto. Es el núcleo que después usará la app de Tauri.

Uso:

    cargo run --release                 # usa %USERPROFILE%\.claude\projects
    cargo run --release -- C:\ruta      # o una carpeta concreta

Salida: JSON por stdout (totales, días de 30, modelos con costo estimado, proyectos).

Notas:
- Cada mensaje se cuenta una vez aunque aparezca en varias líneas (dedupe por `message.id`).
- Los días son UTC.
- El costo solo sale para modelos con precio en `price_per_million`. Verifica los precios en platform.claude.com antes de confiar en el número.
