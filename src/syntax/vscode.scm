; Ajustes para que los colores salgan como en VSCode con "Dark Modern". Va después de la
; consulta de JavaScript o TypeScript: sus reglas mandan sobre las generales.

; Constantes declaradas con `const`.
(lexical_declaration
  kind: "const"
  (variable_declarator
    name: (identifier) @constant))
(lexical_declaration
  kind: "const"
  (variable_declarator
    name: (array_pattern (identifier) @constant)))
(lexical_declaration
  kind: "const"
  (variable_declarator
    name: (object_pattern (shorthand_property_identifier_pattern) @constant)))

; Los nombres de función van en amarillo aunque empiecen con mayúscula (componentes).
(function_declaration
  name: (identifier) @function)
(function_expression
  name: (identifier) @function)
(variable_declarator
  name: (identifier) @function
  value: [(function_expression) (arrow_function)])
(call_expression
  function: (identifier) @function)

; Palabras de control de flujo y de módulos, en morado.
[
  "as"
  "await"
  "break"
  "case"
  "catch"
  "continue"
  "debugger"
  "default"
  "do"
  "else"
  "export"
  "finally"
  "for"
  "from"
  "if"
  "import"
  "return"
  "switch"
  "throw"
  "try"
  "while"
  "with"
  "yield"
] @variant

; Operadores que son palabra, y la flecha.
[
  "delete"
  "in"
  "instanceof"
  "new"
  "typeof"
  "void"
  "=>"
] @keyword

[
  (true)
  (false)
  (null)
  (undefined)
] @boolean

[
  (this)
  (super)
] @variable.special

(escape_sequence) @string.escape
(regex) @string.regex
