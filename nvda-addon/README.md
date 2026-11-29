# Math Notebook for NVDA (add-on)

An NVDA add-on for the native Math Notebook window (`MathNotebook.exe`, Math Notebook 0.9).

## What it does

- **Equations inside the text.** NVDA's own maths support speaks each equation where it stands in the text: MathCAT, or Access8Math if that is the maths reader you use. This works when you read by line, by word or by character, as in a web page or in Word.
- **Browse mode, as in Word.** NVDA+Space switches between editing (focus mode) and browse mode. In browse mode, H and Shift+H go from heading to heading, 1 to 6 go by heading level, and NVDA+F7 lists the headings.
- **Each equation once.** Reading by line, an equation is said in the maths reader's words only, as in Word: its typed form inside the line is left out (NVDA's Word support does the same). Moving by word or character still reads its typed characters.
- **Answer lines.** An empty line that has a name, such as a PDF's "Your answer to problem 1", is read by that name instead of "blank".
- **The status line.** NVDA+End reads the notebook's status line: the last message, the line you are on and the word count. The status line does not speak on its own. In the notebook, F6 goes document → toolbar → status line → document.

The notebook needs its setting Help > Settings, "Equations inside the document for NVDA, as in Word", turned on.

**The add-on is optional.** The document presents itself to NVDA as a Word document, so NVDA's own Word support already gives, with no add-on: the equations in the maths reader's words, each once per line; browse mode with H for headings; and NVDA+End, which finds the status line at the window's bottom-left corner. What only the add-on adds: an empty answer line is read by its name alone (without it, NVDA says "embedded object" after the name), and the notebook does not depend on looking like Word.

## Installing

1. Run `python build.py` here. It makes `mathNotebook-0.3.1.nvda-addon`.
2. Open that file with NVDA running and answer Yes to install it, then restart NVDA.
3. NVDA menu > Tools > Add-on store > Installed add-ons lists it as "Math Notebook"; it can be turned off or removed there.

## Where it acts, and where it does not

- **Only in the native notebook (`MathNotebook.exe`, and `nb-native.exe` as it was built before).** NVDA loads the app module for those programs alone. NVDA names a program by its file name without ".exe", in lower case, with only dots changed, so `Math Notebook.exe` is "math notebook" and can never match "mathnotebook". The installed Math Notebook 0.8.2.2 (`Math Notebook.exe`) and every other program are not touched. The app module's name, `nbNativeMathNotebook`, is not the name of any program, so NVDA never loads it for another one by its file name.
- **Inside the notebook, only its document.** Only elements of the document's window (window class `MathNotebookDocument`) get the add-on's classes. The menus, the toolbar, the dialogs and graph mode are left to NVDA as they are.
- **Nothing else.** It has no keys of its own, changes no NVDA setting, and listens to no events. NVDA+Space, H and NVDA+End are NVDA's own keys. The add-on only tells them what the notebook's document and status line are.
- To turn it off: NVDA menu > Tools > Add-on store > Installed add-ons > Math Notebook > Disable (or Remove), then restart NVDA.

## How it works (for developers)

- `globalPlugins/mathNotebookRegister.py` ties the app module to `MathNotebook.exe` and `nb-native.exe` and to nothing else, using NVDA's documented `appModuleHandler.registerExecutableWithAppModule`. A hyphen cannot be part of a Python module name.
- `appModules/nbNativeMathNotebook.py`:
  - Elements of the window class `MathNotebookDocument` get their own overlay classes, and NVDA's Word classes are taken away there (the document also presents itself to NVDA as Word's, for use without the add-on).
  - The document's TextInfo makes the elements inside the text as the add-on's own node class (`controlFieldNVDAObjectClass`, as NVDA's Word support does). Without this, NVDA would make plain UIA objects, which have no MathML.
  - An element that carries MathML has the maths role, and its text field carries the MathML, which NVDA's speech (`_extendSpeechSequence_addMathForTextInfo`) hands to the maths reader. An element without maths raises `LookupError` for `mathMl`, as NVDA's own objects do, and keeps its own role.
  - The MathML is read from the custom UI Automation property `MathNotebook.MathML` (GUID `{6E2D9B0A-4C3F-4E1B-9A57-2B8F0C1D7E31}`), or else from Word's `Word.MathML`.
  - The document's tree interceptor is NVDA's `UIABrowseModeDocument`, made only on NVDA+Space (as in Word). Its heading navigation uses the heading styles the document reports.
  - `_get_statusBar` finds the element with the AutomationId `nb-status`. If it cannot, NVDA's own way of finding a status bar is used.
- Licence: MIT, like the rest of this repository. It imports NVDA's modules (GPL) at run time, like every NVDA add-on.

## Tested so far

- `python test_addon.py` checks the add-on's own logic, with small stand-ins for NVDA's modules (41 checks, including NVDA's rule for which program gets which app module):
  - only MathNotebook.exe and nb-native.exe are registered, never the installed 0.8.2.2;
  - an empty line's label is said instead of "blank", a label over words is left alone;
  - only the document window is changed;
  - equations are maths fields with their MathML, and plain text is left alone with no error;
  - NVDA+End finds the status line and falls back to NVDA's own way.
- Every NVDA name it uses exists in NVDA 2026.3.1, checked in NVDA's own `library.zip`. So does the behaviour it relies on: `NVDAObject.mathMl` raises `LookupError`, and Word's TextInfo sets `controlFieldNVDAObjectClass`.
- The notebook's document gives `MathNotebook.MathML` (checked with a UI Automation probe: the same MathML as `Word.MathML`).
- Not yet heard with NVDA: that is the author's ear test.
