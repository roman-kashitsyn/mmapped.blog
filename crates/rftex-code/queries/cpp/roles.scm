; Definitions.
(function_declarator declarator: (identifier) @defun)

(type_definition declarator: (type_identifier) @typedef)
(type_definition declarator: (pointer_declarator declarator: (type_identifier) @typedef))
(type_definition declarator: (array_declarator declarator: (type_identifier) @typedef))
; A pointer to a function: `typedef int (*cmp_t)(int);`.
(type_definition
  declarator: (function_declarator
    declarator: (parenthesized_declarator
      (pointer_declarator declarator: (type_identifier) @typedef))))
(struct_specifier name: (type_identifier) @typedef body: (_))
(union_specifier name: (type_identifier) @typedef body: (_))
(enum_specifier name: (type_identifier) @typedef body: (_))
(class_specifier name: (type_identifier) @typedef body: (_))
; Methods, declared in a class or defined out of it: `void Foo::f() {}`.
(function_declarator declarator: (field_identifier) @defun)
(function_declarator declarator: (qualified_identifier name: (identifier) @defun))

(parameter_declaration declarator: (identifier) @variable)
(parameter_declaration declarator: (_ declarator: (identifier) @variable))
(init_declarator declarator: (identifier) @variable)
(init_declarator declarator: (_ declarator: (identifier) @variable))
(declaration declarator: (identifier) @variable)

; The grammar's highlights miss these.
[
  "goto"
  (auto)
  "register"
  "restrict"
  "thread_local"
  "_Alignas"
  "_Alignof"
  "_Atomic"
  "_Generic"
  "_Noreturn"
  "alignas"
  "alignof"
  "constexpr"
] @keyword
(char_literal) @string

; Built-in types read as keywords.
[
  (primitive_type)
  (sized_type_specifier)
] @keyword

; Other names.
[
  (identifier)
  (type_identifier)
  (field_identifier)
  (statement_identifier)
  (namespace_identifier)
] @identifier
