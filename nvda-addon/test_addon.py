"""Checks the add-on's own logic without NVDA: NVDA's modules are replaced by small stand-ins
that behave as NVDA's do where the add-on relies on them (checked in NVDA 2026.3.1's
library.zip: NVDAObject.mathMl raises LookupError when there is none; UIATextInfo makes the
objects inside the text from controlFieldNVDAObjectClass). Run: python test_addon.py

What it checks:
- only nb-native is registered, never the installed 0.8.2.2 app ("math notebook");
- the app module changes objects of the notebook's document window only;
- in the text, an equation is a maths field with its MathML, and plain text is left as it was,
  with no error;
- NVDA+End finds the status line, and falls back to NVDA's own way when it cannot.
"""

import enum
import importlib.util
import pathlib
import sys
import types

here = pathlib.Path(__file__).parent / "addon"


def module(name, **attrs):
	m = types.ModuleType(name)
	m.__dict__.update(attrs)
	sys.modules[name] = m
	return m


# ---------- stand-ins for NVDA ----------
registered = {}
module("appModuleHandler",
	AppModule=type("AppModule", (), {}),
	registerExecutableWithAppModule=lambda exe, mod: registered.__setitem__(exe, mod),
	unregisterExecutable=lambda exe: registered.pop(exe, None))
module("globalPluginHandler", GlobalPlugin=type("GlobalPlugin", (), {"__init__": lambda self: None, "terminate": lambda self: None}))


class Role(enum.Enum):
	MATH = "math"
	EDITABLETEXT = "edit"
	STATICTEXT = "text"


module("controlTypes", Role=Role)


class COMError(Exception):
	pass


module("comtypes", COMError=COMError, GUID=lambda s: s)
module("comInterfaces")
module("comInterfaces.UIAutomationClient", TreeScope_Descendants=4)
module("logHandler", log=types.SimpleNamespace(debugWarning=lambda *a: None))

UIA_DocumentControlTypeId = 50030


class UIA:
	"""Like NVDA's UIA object, as far as the add-on uses it."""

	def __init__(self, props=None, windowClassName="", controlType=50020, role=Role.STATICTEXT, UIAElement=None):
		self.props = props or {}
		self.windowClassName = windowClassName
		self.UIAElement = UIAElement or types.SimpleNamespace(cachedControlType=controlType)
		self._role = role

	def _getUIACacheablePropertyValue(self, pid):
		if pid not in self.props:
			raise COMError("not supported")
		return self.props[pid]

	# NVDA's base: no MathML raises LookupError (NVDAObjects/__init__.py, NVDAObject._get_mathMl)
	def _get_mathMl(self):
		raise LookupError("no maths")

	def _get_role(self):
		return self._role

	# NVDA turns _get_x into a property x (baseObject.AutoPropertyObject)
	mathMl = property(lambda self: self._get_mathMl())
	role = property(lambda self: self._get_role())


class UIATextInfo:
	def _getControlFieldForUIAObject(self, obj, isEmbedded=False, startOfNode=False, endOfNode=False):
		return {"role": obj.role}

	def _get_controlFieldNVDAObjectClass(self):
		return UIA

	controlFieldNVDAObjectClass = property(lambda self: self._get_controlFieldNVDAObjectClass())


class FieldCommand:
	def __init__(self, command, field):
		self.command = command
		self.field = field


module("textInfos", FieldCommand=FieldCommand)
mathPres = module("mathPres", speechProvider=object(), brailleProvider=None)


class CustomPropertyInfo:
	def __init__(self, guid, programmaticName, uiaType):
		self.programmaticName = programmaticName
		self.id = programmaticName  # NVDA registers it and gives an int; a name is enough here


module("NVDAObjects")
module("NVDAObjects.UIA", UIA=UIA, UIATextInfo=UIATextInfo)
handler = types.SimpleNamespace()
module("UIAHandler", UIA_DocumentControlTypeId=UIA_DocumentControlTypeId, UIA_AutomationIdPropertyId=30011, handler=handler)
module("UIAHandler.browseMode", UIABrowseModeDocument=type("UIABrowseModeDocument", (), {}))
module("UIAHandler.customProps", CustomPropertyInfo=CustomPropertyInfo, UIAutomationType=types.SimpleNamespace(STRING=1))
foreground = types.SimpleNamespace(windowHandle=1234)
module("api", getForegroundObject=lambda: foreground)


def load(path, name):
	spec = importlib.util.spec_from_file_location(name, path)
	m = importlib.util.module_from_spec(spec)
	spec.loader.exec_module(m)
	return m


reg = load(here / "globalPlugins" / "mathNotebookRegister.py", "mathNotebookRegister")
am = load(here / "appModules" / "nbNativeMathNotebook.py", "nbNativeMathNotebook")
failures = []


def check(ok, what):
	print(("ok   " if ok else "FAIL ") + what)
	if not ok:
		failures.append(what)


# ---------- only nb-native ----------
plugin = reg.GlobalPlugin()
check(registered == {"mathnotebook": "nbNativeMathNotebook", "nb-native": "nbNativeMathNotebook"}, f"only MathNotebook.exe and nb-native.exe are registered: {registered}")
check("math notebook" not in registered, "the installed 0.8.2.2 app (Math Notebook.exe, NVDA's \"math notebook\") is not")
check(not (here / "appModules" / "mathnotebook.py").exists(), "no app module named after a program file (mathnotebook)")
plugin.terminate()
check(registered == {}, "unregistered when the add-on stops")


# NVDA's rule for which app module a program gets (appModuleHandler, NVDA 2026.3.1):
# getAppNameFromProcessID takes the file name without ".exe", in lower case; then
# _getPossibleAppModuleNamesForExecutable tries the add-ons' registrations, NVDA's own table, and
# the name with dots made underscores. Spaces are kept, so no module can be named after it.
def nvdaModulesFor(exeFile, registrations, nvdaTable=()):
	import os
	name = os.path.splitext(os.path.basename(exeFile))[0].lower()
	return [m for m in (registrations.get(name), dict(nvdaTable).get(name), name.replace(".", "_")) if m]


for regs, title in [
	({"nb-native": "nbNativeMathNotebook"}, "0.2.0's registration"),
	(dict.fromkeys(reg.EXECUTABLES, "nbNativeMathNotebook"), "this add-on's registration"),
]:
	old = nvdaModulesFor(r"C:\Users\x\AppData\Local\Programs\Math Notebook\Math Notebook.exe", regs)
	check(old == ["math notebook"] and "nbNativeMathNotebook" not in old, f"{title}: 0.8.2.2's Math Notebook.exe gets no module of ours ({old})")
	check("nbNativeMathNotebook" in nvdaModulesFor("nb-native.exe", regs), f"{title}: nb-native.exe gets the add-on")
check("nbNativeMathNotebook" in nvdaModulesFor("MathNotebook.exe", {"mathnotebook": "nbNativeMathNotebook"}), "MathNotebook.exe would get it once registered as mathnotebook")
check(nvdaModulesFor("Math.Notebook.exe", {}) == ["math_notebook"], "the rule: only dots become underscores")

# ---------- overlay classes: the document window only ----------
app = am.AppModule()
word = [type("WordDocument", (), {}), type("WordDocumentNode", (), {})]
for cls, title in [("Chrome_WidgetWin_1", "another program's window"), ("Button", "a button"), ("MathNotebookMain", "the notebook's own main window")]:
	clsList = [UIA] + word
	app.chooseNVDAObjectOverlayClasses(UIA(windowClassName=cls), clsList)
	check(clsList == [UIA] + word, f"{title} is left as NVDA makes it")
clsList = [UIA]
app.chooseNVDAObjectOverlayClasses(object(), clsList)
check(clsList == [UIA], "an object that is not UI Automation is left alone")
clsList = [UIA] + word
app.chooseNVDAObjectOverlayClasses(UIA(windowClassName="MathNotebookDocument", controlType=UIA_DocumentControlTypeId), clsList)
check(clsList == [am.MathNotebookDocument, UIA], f"the document: its own class, Word's taken away: {[c.__name__ for c in clsList]}")
clsList = [UIA] + word
app.chooseNVDAObjectOverlayClasses(UIA(windowClassName="MathNotebookDocument"), clsList)
check(clsList == [am.MathNotebookNode, UIA], "an element in the document: the node class")
bad = UIA(windowClassName="MathNotebookDocument")
bad.UIAElement = type("Gone", (), {"cachedControlType": property(lambda self: (_ for _ in ()).throw(COMError("gone")))})()
clsList = [UIA]
app.chooseNVDAObjectOverlayClasses(bad, clsList)
check(clsList == [UIA], "an element that has gone away is left alone, with no error")

# ---------- maths in the text ----------
MATHML = '<math><mi>x</mi></math>'


class Node(am.MathNotebookNode):
	pass


info = am.MathNotebookTextInfo()
check(info.controlFieldNVDAObjectClass is am.MathNotebookNode, "objects in the text are made as the notebook's nodes")
eq = Node(props={"MathNotebook.MathML": MATHML})
eq_word = Node(props={"Word.MathML": MATHML})
plain = Node(props={})
odd = Node(props={"MathNotebook.MathML": "not maths"})
for obj, title in [(eq, "own property"), (eq_word, "Word's property")]:
	field = info._getControlFieldForUIAObject(obj)
	check(field.get("role") == Role.MATH and field.get("mathml") == MATHML, f"an equation ({title}) is a maths field with its MathML")
	check(info.getMathMl(field) == MATHML, f"getMathMl gives NVDA the MathML ({title})")
	check(obj.role == Role.MATH, f"an equation's role is maths ({title})")
for obj, title in [(plain, "plain text"), (odd, "a property that is not MathML")]:
	try:
		field = info._getControlFieldForUIAObject(obj)
		check("mathml" not in field and field["role"] == Role.STATICTEXT, f"{title}: no maths, its own role kept")
	except Exception as error:
		check(False, f"{title}: error {error!r}")
	check(obj.role == Role.STATICTEXT, f"{title}: role not changed")
	try:
		obj.mathMl
		check(False, f"{title}: mathMl should raise LookupError, as NVDA's does")
	except LookupError:
		check(True, f"{title}: mathMl raises LookupError, as NVDA's does")
try:
	info.getMathMl({"role": Role.STATICTEXT})
	check(False, "getMathMl on a field without maths raises LookupError")
except LookupError:
	check(True, "getMathMl on a field without maths raises LookupError")
# an element whose property cannot be read (COM error) is plain, not an error
check(Node(props={}).role == Role.STATICTEXT, "a COM error reading the property is no maths, not an error")

# ---------- labels (accessible-doc): an empty line's name is said instead of "blank" ----------
class LabelNode(Node):
	def __init__(self, automationId, name, text):
		super().__init__(props={})
		self.UIAAutomationId = automationId
		self.name = name
		self.UIAElement = types.SimpleNamespace(text=text)


info.obj = types.SimpleNamespace(UIATextPattern=types.SimpleNamespace(
	RangeFromChild=lambda element: types.SimpleNamespace(GetText=lambda n: element.text)))
field = info._getControlFieldForUIAObject(LabelNode("accessible-doc-label:answer-3", "Your answer to problem 1", "\n"))
check(field.get("nameIsContent") is True and field.get("name") == "Your answer to problem 1" and field["role"] == Role.STATICTEXT, f"an empty line's label is said as the line: {field}")
field = info._getControlFieldForUIAObject(LabelNode("accessible-doc-label:title", "Title", "The chain rule"))
check("nameIsContent" not in field, "a label over words leaves the words to be read")
field = info._getControlFieldForUIAObject(LabelNode("something-else", "Other", "\n"))
check("nameIsContent" not in field, "an element that is not a label is left alone")
info.obj = types.SimpleNamespace(UIATextPattern=types.SimpleNamespace(RangeFromChild=lambda e: (_ for _ in ()).throw(COMError("gone"))))
field = info._getControlFieldForUIAObject(LabelNode("accessible-doc-label:answer-3", "Your answer", "\n"))
check("nameIsContent" not in field, "a label whose range cannot be read is left alone, with no error")

# ---------- an equation said once when reading by line ----------
eqStart = FieldCommand("controlStart", {"role": Role.MATH, "mathml": "<math/>"})
eqEnd = FieldCommand("controlEnd", None)
inner = FieldCommand("controlStart", {"role": Role.STATICTEXT})
innerEnd = FieldCommand("controlEnd", None)
line = ["d/dx is ", eqStart, "x^2", inner, "- 4", innerEnd, eqEnd, " here."]
UIATextInfo.getTextWithFields = lambda self, formatConfig=None: list(line)
info = am.MathNotebookTextInfo()
got = info.getTextWithFields({"extraDetail": False})
check(got == ["d/dx is ", eqStart, eqEnd, " here."], "reading by line: the typed form inside the maths field is left out, the field stays")
check(info.getTextWithFields({"extraDetail": True}) == line, "moving by word or character: the typed form stays")
check(info.getTextWithFields(None) == ["d/dx is ", eqStart, eqEnd, " here."], "no settings given: as reading by line")
plain = ["no maths ", inner, "here", innerEnd]
UIATextInfo.getTextWithFields = lambda self, formatConfig=None: list(plain)
check(info.getTextWithFields({}) == plain, "text without maths is left as it is")
UIATextInfo.getTextWithFields = lambda self, formatConfig=None: list(line)
mathPres.speechProvider = None
check(info.getTextWithFields({}) == line, "no maths reader: the typed form is kept (it is all there is to hear)")
mathPres.speechProvider = object()

# ---------- browse mode ----------
check(am.MathNotebookDocument.shouldCreateTreeInterceptor is False, "focus mode by default; browse mode only on NVDA+Space")
check(am.MathNotebookDocument.TextInfo is am.MathNotebookTextInfo, "the document reads through the maths-aware text")

# ---------- NVDA+End ----------
status = types.SimpleNamespace(name="status element")
root = types.SimpleNamespace(FindFirst=lambda scope, cond: status if (scope, cond) == (4, ("prop", 30011, "nb-status")) else None)
handler.clientObject = types.SimpleNamespace(
	ElementFromHandle=lambda h: root if h == 1234 else None,
	CreatePropertyCondition=lambda pid, value: ("prop", pid, value),
)
bar = app._get_statusBar()
check(isinstance(bar, UIA) and bar.UIAElement is status, "NVDA+End finds the status line by its id")
root.FindFirst = lambda scope, cond: None
try:
	app._get_statusBar()
	check(False, "no status line: NVDA's own way is used")
except NotImplementedError:
	check(True, "no status line: NVDA's own way is used (NotImplementedError)")
handler.clientObject = types.SimpleNamespace(ElementFromHandle=lambda h: (_ for _ in ()).throw(COMError("no window")))
try:
	app._get_statusBar()
	check(False, "a COM error: NVDA's own way is used")
except NotImplementedError:
	check(True, "a COM error: NVDA's own way is used")

print(f"\n{'all passed' if not failures else f'{len(failures)} failed'}")
sys.exit(1 if failures else 0)
