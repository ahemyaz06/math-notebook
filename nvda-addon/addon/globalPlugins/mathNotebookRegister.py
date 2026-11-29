# Math Notebook for NVDA: ties the app module to the notebook's program file.
# NVDA finds an app module by the program's file name, and "nb-native" (with a hyphen) cannot be
# the name of a Python module, so it is registered here, NVDA's documented way to do it.
#
# The app module has a name no program has (nbNativeMathNotebook), so NVDA never loads it for
# another program by its file name.
# Only MathNotebook.exe and nb-native.exe. Not "Math Notebook.exe": that is the installed 0.8.2.2 app (Electron), which
# this add-on must never touch. This plugin does nothing else: no keys, no events, no settings.

import appModuleHandler
import globalPluginHandler

# The native notebook's program file names (without ".exe", in lower case, as NVDA gives them):
# MathNotebook.exe from 0.9 on, and nb-native.exe as it was built before. Never "math notebook"
# (with the space): that is the installed 0.8.2.2.
EXECUTABLES = ("mathnotebook", "nb-native")


class GlobalPlugin(globalPluginHandler.GlobalPlugin):
	def __init__(self):
		super().__init__()
		for name in EXECUTABLES:
			appModuleHandler.registerExecutableWithAppModule(name, "nbNativeMathNotebook")

	def terminate(self):
		for name in EXECUTABLES:
			appModuleHandler.unregisterExecutable(name)
		super().terminate()
