# Math Notebook for NVDA: the app module for the native Math Notebook window (MathNotebook.exe).
#
# The notebook's document is a UI Automation text document (crates/accessible-doc). Each equation
# in it is an element that carries its MathML. This module:
# - gives each equation NVDA's maths role and its MathML, so NVDA's own maths support (MathCAT or
#   Access8Math, whichever the user has) speaks it inside the text, as in a web page or in Word;
# - gives the document NVDA's UI Automation browse mode (NVDA+Space, as in Word), where H and the
#   other quick navigation keys move by heading and so on;
# - lets NVDA+End (read the status bar) read the notebook's status line;
# - says the name of an empty line that has one ("Your answer to problem 1") instead of "blank".
#
# Where it acts: an app module is only ever loaded for the program it is registered for, here
# MathNotebook.exe and nb-native.exe alone (globalPlugins/mathNotebookRegister.py). Inside that program it changes only
# the elements of the notebook's document window (window class MathNotebookDocument); the menus,
# the toolbar, dialogs and every other program are left to NVDA as they are. It has no keys of its
# own and changes no NVDA setting.
#
# It uses only NVDA's documented ways for add-ons: an app module, overlay classes, and a custom
# UI Automation property registered by its GUID. Without this add-on, NVDA still reads the
# equations, through the Word-compatible property the document also carries.

import appModuleHandler
import controlTypes
import mathPres
import textInfos
import UIAHandler
from comInterfaces.UIAutomationClient import TreeScope_Descendants
from comtypes import COMError, GUID
from logHandler import log
from NVDAObjects.UIA import UIA, UIATextInfo
from UIAHandler.browseMode import UIABrowseModeDocument
from UIAHandler.customProps import CustomPropertyInfo, UIAutomationType

# The window class of the document's own child window (apps/nb-native/src/uiadoc.rs).
DOCUMENT_WINDOW_CLASS = "MathNotebookDocument"
# The status line's AutomationId (apps/nb-native/src/app.rs, status_bar).
STATUS_AUTOMATION_ID = "nb-status"
# The AutomationId of the document's labels (crates/accessible-doc, Label).
LABEL_AUTOMATION_ID_PREFIX = "accessible-doc-label:"

# Where an equation's MathML is: the notebook's own property first, then Word's (which the
# document also carries, so that NVDA reads the maths without this add-on too).
MATHML_PROPERTIES = (
	CustomPropertyInfo(
		guid=GUID("{6E2D9B0A-4C3F-4E1B-9A57-2B8F0C1D7E31}"),
		programmaticName="MathNotebook.MathML",
		uiaType=UIAutomationType.STRING,
	),
	CustomPropertyInfo(
		guid=GUID("{FA170AB3-3229-4E7C-827F-DD05EE0481D9}"),
		programmaticName="Word.MathML",
		uiaType=UIAutomationType.STRING,
	),
)


def mathMlOf(obj):
	"""The MathML an element of the notebook's document carries, or None."""
	for info in MATHML_PROPERTIES:
		try:
			value = obj._getUIACacheablePropertyValue(info.id)
		except (COMError, ValueError, LookupError):
			continue
		if isinstance(value, str) and value.lstrip().startswith("<"):
			return value
	return None


def withoutMathText(fields):
	"""The fields with everything inside each maths field (a field with "mathml") taken out; the
	field's own start and end stay, so the maths reader still says it."""
	out = []
	level = 0
	inMath = None  # the level of the maths field being passed over
	for item in fields:
		isCommand = isinstance(item, textInfos.FieldCommand)
		if isCommand and item.command == "controlStart":
			level += 1
			if inMath is None:
				out.append(item)
				if item.field and item.field.get("mathml"):
					inMath = level
		elif isCommand and item.command == "controlEnd":
			if inMath is None:
				out.append(item)
			elif level == inMath:
				out.append(item)
				inMath = None
			level -= 1
		elif inMath is None:
			out.append(item)
	return out


class MathNotebookNode(UIA):
	"""An element of the notebook's document: an equation has the maths role and its MathML."""

	def _get_mathMl(self):
		mathMl = mathMlOf(self)
		if not mathMl:
			# NVDA's own rule for an object without maths (NVDAObject.mathMl)
			raise LookupError("No MathML here.")
		return mathMl

	def _get_role(self):
		try:
			self.mathMl
		except LookupError:
			return super()._get_role()
		return controlTypes.Role.MATH


class MathNotebookTextInfo(UIATextInfo):
	"""The document's text: an equation in it is a maths field with its MathML (as NVDA's Word
	support does it: NVDAObjects/UIA/wordDocument.py, WordDocumentTextInfo)."""

	def _get_controlFieldNVDAObjectClass(self):
		# the elements inside the text are made as the notebook's own nodes, so that an equation
		# has its MathML (NVDA would otherwise make plain UIA objects, which have none)
		return MathNotebookNode

	def _getControlFieldForUIAObject(self, obj, isEmbedded=False, startOfNode=False, endOfNode=False):
		field = super()._getControlFieldForUIAObject(
			obj,
			isEmbedded=isEmbedded,
			startOfNode=startOfNode,
			endOfNode=endOfNode,
		)
		if self._isLabelOnEmptyLine(obj):
			# A label that names an empty line (accessible-doc's labels: "Your answer to
			# problem 1"): its name is what the line says, instead of "blank".
			field["role"] = controlTypes.Role.STATICTEXT
			field["nameIsContent"] = True
			field["name"] = obj.name
			return field
		try:
			mathMl = obj.mathMl
		except LookupError:
			return field
		field["role"] = controlTypes.Role.MATH
		field["mathml"] = mathMl
		return field

	def _isLabelOnEmptyLine(self, obj):
		"""A label of the document (AutomationId "accessible-doc-label:...") whose text is only a
		line break. A label over words is left as NVDA reads it: its words are read."""
		try:
			if not str(obj.UIAAutomationId or "").startswith(LABEL_AUTOMATION_ID_PREFIX):
				return False
			text = self.obj.UIATextPattern.RangeFromChild(obj.UIAElement).GetText(-1)
		except (COMError, AttributeError):
			return False
		return not text.strip()

	def getMathMl(self, field):
		mathMl = field.get("mathml")
		if not mathMl:
			raise LookupError("This field has no MathML.")
		return mathMl

	def getTextWithFields(self, formatConfig=None):
		"""As NVDA's Word support does (WordDocumentTextInfo.getTextWithFields): when reading by
		line, and a maths reader (MathCAT, Access8Math) is there, an equation's typed form inside its
		maths field is left out, so it is heard once, in the maths reader's words. Moving by word or
		character (extraDetail) keeps it, so its characters can still be read one by one. (Without
		this, each equation was said in MathCAT's words and then again as typed: the author, add-on
		0.3.0, 2026-11-27.)"""
		fields = super().getTextWithFields(formatConfig)
		if formatConfig and formatConfig.get("extraDetail"):
			return fields
		if not (mathPres.speechProvider or mathPres.brailleProvider):
			return fields
		return withoutMathText(fields)


class MathNotebookDocument(UIA):
	"""The document itself: focus mode as an editor, browse mode on NVDA+Space (as in Word).
	(Browse mode reads through this document's own TextInfo, so equations are maths there too.)"""

	TextInfo = MathNotebookTextInfo
	treeInterceptorClass = UIABrowseModeDocument
	shouldCreateTreeInterceptor = False


class AppModule(appModuleHandler.AppModule):
	def chooseNVDAObjectOverlayClasses(self, obj, clsList):
		if not isinstance(obj, UIA):
			return
		try:
			if obj.windowClassName != DOCUMENT_WINDOW_CLASS:
				return
			isDocument = obj.UIAElement.cachedControlType == UIAHandler.UIA_DocumentControlTypeId
		except COMError:
			return
		# The document says it is Word's for NVDA without this add-on; with it, NVDA's Word
		# classes are not wanted here (this window only).
		clsList[:] = [c for c in clsList if c.__name__ not in ("WordDocument", "WordDocumentNode")]
		clsList.insert(0, MathNotebookDocument if isDocument else MathNotebookNode)

	def _get_statusBar(self):
		"""The notebook's status line, for NVDA+End. When it cannot be found, NVDA's own way of
		finding a status bar is used, as in any program."""
		import api

		try:
			handler = UIAHandler.handler
			root = handler.clientObject.ElementFromHandle(api.getForegroundObject().windowHandle)
			condition = handler.clientObject.CreatePropertyCondition(
				UIAHandler.UIA_AutomationIdPropertyId,
				STATUS_AUTOMATION_ID,
			)
			element = root.FindFirst(TreeScope_Descendants, condition)
		except (COMError, AttributeError) as error:
			log.debugWarning(f"Math Notebook: no status line ({error})")
			raise NotImplementedError
		if not element:
			raise NotImplementedError
		return UIA(UIAElement=element)
