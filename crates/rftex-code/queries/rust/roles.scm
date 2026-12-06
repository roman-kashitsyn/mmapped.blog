; Definitions.
(function_item name: (identifier) @defun)
(function_signature_item name: (identifier) @defun)
(macro_definition name: (identifier) @defun)
; A listing that stops before the closing brace leaves the header of its
; function in an error node.
(ERROR "fn" . (identifier) @defun)

(struct_item name: (type_identifier) @typedef)
(enum_item name: (type_identifier) @typedef)
(union_item name: (type_identifier) @typedef)
(type_item name: (type_identifier) @typedef)
(trait_item name: (type_identifier) @typedef)
(associated_type name: (type_identifier) @typedef)

(parameter pattern: (identifier) @variable)
(parameter pattern: (mut_pattern (identifier) @variable))
(closure_parameters (identifier) @variable)
(let_declaration pattern: (identifier) @variable)
(let_declaration pattern: (mut_pattern (identifier) @variable))
(let_declaration pattern: (tuple_pattern (identifier) @variable))
(for_expression pattern: (identifier) @variable)
(static_item name: (identifier) @variable)
(const_item name: (identifier) @variable)

; Macro bodies are bare tokens, where contextual keywords are only names.
(token_tree ["default" "gen" "raw" "union"] @none)

; Booleans and the `'static` lifetime read as keywords.
(boolean_literal) @keyword
((lifetime (identifier) @keyword) (#eq? @keyword "static"))

; `self` and `Self` read as keywords.
(self) @keyword
((type_identifier) @keyword (#eq? @keyword "Self"))
((identifier) @keyword (#eq? @keyword "Self"))

; Other names.
[
  (identifier)
  (type_identifier)
  (field_identifier)
  (shorthand_field_identifier)
  (primitive_type)
] @identifier
