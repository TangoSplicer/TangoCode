package uk.tangocode.shell

// wry 0.44 generates `abstract class WryActivity : AppCompatActivity()`.
// Android cannot instantiate an abstract activity: launching it
// directly closes immediately with no error text (Jason's phone,
// 17 Dec 2026). The launcher activity must be a concrete subclass.
// JNI native methods are declared on WryActivity and inherited.
class MainActivity : WryActivity()
