; Definitions.
(function_definition name: (identifier) @defun)

(class_definition name: (identifier) @typedef)

(parameters (identifier) @variable)
(default_parameter name: (identifier) @variable)
(typed_parameter (identifier) @variable)
(typed_default_parameter name: (identifier) @variable)
(lambda_parameters (identifier) @variable)
(assignment left: (identifier) @variable)
(assignment left: (pattern_list (identifier) @variable))
(for_statement left: (identifier) @variable)
(for_statement left: (pattern_list (identifier) @variable))

; Other names.
(identifier) @identifier
