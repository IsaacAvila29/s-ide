# Atajos de edición (macOS)

Siguen los valores por defecto de VSCode. La tabla de la app está en `src/keymap.rs`; los
básicos (copiar, pegar, deshacer, buscar, movimiento) los registra `gpui-kit`.

## Líneas

| Atajo | Acción |
|---|---|
| ⌘X / ⌘C sin selección | Cortar / copiar la línea; ⌘V la pega arriba |
| ⇧⌘K | Borrar línea |
| ⌘↩ / ⇧⌘↩ | Insertar línea abajo / arriba |
| ⌥↑ / ⌥↓ | Mover línea |
| ⇧⌥↑ / ⇧⌥↓ | Duplicar línea |
| ⌃J | Unir líneas |
| ⌘] / ⌘[ | Aumentar / reducir sangría |
| ⌘K ⌘X | Quitar espacios al final de las líneas |

## Sugerencias

| Atajo | Acción |
|---|---|
| ⇥ / ↩ | Aceptar la opción del menú de autocompletado |
| ⇥ | Sin menú abierto, aceptar la sugerencia de Claude |
| ⌃Space | Abrir el autocompletado |
| ⌘I | Chat en línea con Claude; ⇥ o ↩ aplica la propuesta, Esc la descarta |

## Selección y cursores

| Atajo | Acción |
|---|---|
| ⌘L | Seleccionar línea (repetir extiende) |
| ⌘D | Añadir la siguiente coincidencia |
| ⇧⌘L, ⌘F2 | Seleccionar todas las coincidencias |
| ⌥⌘↑ / ⌥⌘↓ | Cursor arriba / abajo |
| ⇧⌥I | Cursor al final de cada línea seleccionada |
| ⌃⇧⌘→ / ⌃⇧⌘← | Ampliar / reducir selección |
| ⇧⌘\ | Ir al paréntesis pareja |

## Comentarios, plegado y vista

| Atajo | Acción |
|---|---|
| ⌘/ | Alternar comentario de línea |
| ⌘K ⌘C / ⌘K ⌘U | Poner / quitar comentario de línea |
| ⇧⌥A | Comentario de bloque |
| ⌥⌘[ / ⌥⌘] | Plegar / desplegar |
| ⌘K ⌘L | Alternar plegado |
| ⌘K ⌘0 / ⌘K ⌘J | Plegar / desplegar todo |
| ⌘K ⌘1…5 | Plegar por nivel |
| ⌥Z | Ajuste de línea |

## Markdown y explorador

| Atajo | Acción |
|---|---|
| ⇧⌘V | Vista previa del Markdown (en la vista previa, vuelve al texto) |
| ⌘K V | Vista previa al lado |
| ⌘C (explorador) | Copiar el archivo para pegarlo en Finder |
| ⌘V (explorador) | Pegar archivos copiados en Finder (copia) |

## Estilo macOS

⌃A / ⌃E (inicio y fin de línea), ⌃F / ⌃B / ⌃P / ⌃N (mover), ⌃H / ⌃D / ⌃K (borrar),
⌃T (transponer), ⌃O (partir la línea).

## Límites y pendientes

- `gpui-kit` solo expone el cursor principal: las operaciones de línea con varios cursores
  actúan sobre ese y dejan uno solo.
- Faltan ⌘U (deshacer cursor), ⌘K ⌘D (saltar coincidencia) y la selección por columnas.
- Faltan funciones, no solo atajos: buscar en el proyecto (⇧⌘F, que hoy abre reemplazar),
  renombrar símbolo (F2), referencias y panel de problemas.
