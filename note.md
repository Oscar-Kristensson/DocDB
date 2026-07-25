The test fail is the result of the string argument being split into two arguments.

#figure(caption: "a cat", label: "cat-pic")[meow] 

  Hash
  Ident("figure")
  LParen
  Text("caption")
  Colon
  Text(" \"a cat\"")
  Comma
  Text(" label")
  Colon
  Text(" \"cat") <-- Two tokens
  Text("pic\"")
  RParen
  LBracket
  Text("meow")
  RBracket


Also, the dash is lost which is another bug