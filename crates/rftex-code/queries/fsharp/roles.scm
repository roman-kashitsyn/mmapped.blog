; Definitions. A binding to a lambda defines a function.
(function_declaration_left . (identifier) @defun)
(function_or_value_defn
  (value_declaration_left
    (identifier_pattern (long_identifier_or_op (identifier) @defun)))
  body: [(fun_expression) (function_expression)])
(value_declaration_left
  (identifier_pattern . (long_identifier_or_op (identifier) @variable) .))
(value_declaration_left
  (paren_pattern
    (repeat_pattern
      (identifier_pattern . (long_identifier_or_op (identifier) @variable) .))))
(value_declaration_left
  (repeat_pattern
    (identifier_pattern . (long_identifier_or_op (identifier) @variable) .)))
(method_or_prop_defn
  name: (property_or_ident method: (identifier) @defun))
(method_or_prop_defn
  name: (property_or_ident . (identifier) @defun .))

(type_name type_name: (_) @typedef)
(exception_definition exception_name: (_) @typedef)
(module_defn (identifier) @typedef)

; Booleans read as keywords.
(bool) @keyword

; The highlights style wildcards and unused parameters as special characters.
(wildcard_pattern) @none
(argument_patterns
  (long_identifier (identifier) @none (#match? @none "^_")))

; Other names.
(identifier) @identifier
