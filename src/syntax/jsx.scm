; JSX (React): etiquetas, componentes y atributos. Va al final de la consulta de
; JavaScript o TypeScript para que mande sobre sus reglas generales (`@variable`).

; Etiquetas HTML (<div>, <span>) y componentes (<Button>, <Foo.Bar>).
(jsx_opening_element
  name: (identifier) @tag)
(jsx_closing_element
  name: (identifier) @tag)
(jsx_self_closing_element
  name: (identifier) @tag)

((jsx_opening_element
  name: (identifier) @type)
  (#match? @type "^[A-Z]"))
((jsx_closing_element
  name: (identifier) @type)
  (#match? @type "^[A-Z]"))
((jsx_self_closing_element
  name: (identifier) @type)
  (#match? @type "^[A-Z]"))

(jsx_opening_element
  name: (member_expression) @type)
(jsx_closing_element
  name: (member_expression) @type)
(jsx_self_closing_element
  name: (member_expression) @type)

; Atributos: <input value={x} onChange={f} />
(jsx_attribute
  (property_identifier) @attribute)

; Signos de las etiquetas y llaves de las expresiones.
(jsx_opening_element
  [
    "<"
    ">"
  ] @punctuation.bracket)
(jsx_closing_element
  [
    "</"
    ">"
  ] @punctuation.bracket)
(jsx_self_closing_element
  [
    "<"
    "/>"
  ] @punctuation.bracket)
(jsx_expression
  [
    "{"
    "}"
  ] @punctuation.special)
