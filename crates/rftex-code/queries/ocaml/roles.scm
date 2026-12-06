; Definitions. A binding with parameters defines a function.
(let_binding pattern: (value_name) @defun (parameter))
(let_binding pattern: (value_name) @defun body: (fun_expression))
(let_binding pattern: (value_name) @defun body: (function_expression))
(let_binding pattern: (value_name) @variable)
(let_binding pattern: (tuple_pattern (value_name) @variable))
(let_binding pattern: (typed_pattern pattern: (value_name) @variable))

(type_binding name: (type_constructor) @typedef)
(module_binding (module_name) @typedef)
(module_type_definition (module_type_name) @typedef)

; Booleans read as keywords.
(boolean) @keyword

; Other names.
[
  (value_name)
  (value_pattern)
  (type_constructor)
  (field_name)
  (constructor_name)
  (module_name)
  (module_type_name)
  (label_name)
] @identifier
