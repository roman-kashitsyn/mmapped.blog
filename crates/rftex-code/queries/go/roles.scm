; Definitions.
(function_declaration name: (identifier) @defun)
(method_declaration name: (field_identifier) @defun)

(type_spec name: (type_identifier) @typedef)
(type_alias name: (type_identifier) @typedef)

(parameter_declaration name: (identifier) @variable)
(variadic_parameter_declaration name: (identifier) @variable)
(var_spec name: (identifier) @variable)
(const_spec name: (identifier) @variable)
(short_var_declaration left: (expression_list (identifier) @variable))
(range_clause left: (expression_list (identifier) @variable))

; Other names.
[
  (identifier)
  (type_identifier)
  (field_identifier)
  (package_identifier)
] @identifier
