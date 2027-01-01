"""Check installer ownership and Programs shortcut independently of CAB signing."""
from pathlib import Path
import unittest
from xml.etree import ElementTree

TEMPLATES = Path(__file__).resolve().parents[1] / "tools/runtime-cab"


def installer(name):
    return ElementTree.parse(TEMPLATES / f"{name}.xml").getroot()


def files(root):
    return {
        (directory.get("type"), leaf.get("type")):
            leaf.find("characteristic[@type='Extract']/parm[@name='Source']").get("value")
        for directory in root.findall("characteristic[@type='FileOperation']/characteristic")
        for leaf in directory.findall("characteristic")
        if leaf.find("characteristic[@type='Extract']") is not None
    }


class RuntimeCabTests(unittest.TestCase):
    def test_runtime_owns_only_project_files_and_records_version(self):
        root = installer("runtime")
        self.assertEqual(files(root), {
            (r"\Windows", "wince-tls.dll"): "runtime.001",
            (r"\Program Files\WinCERuntime", "ca-bundle.pem"): "runtime.002",
            (r"\Program Files\WinCERuntime", "Mbed-TLS-LICENSE.txt"): "runtime.003",
        })
        windows = root.find(r"characteristic[@type='FileOperation']/characteristic[@type='\Windows']")
        self.assertIsNone(windows.find("characteristic[@type='MakeDir']"))
        registry = root.find("characteristic[@type='Registry']/characteristic")
        self.assertEqual(registry.get("type"), r"HKLM\Software\Rust WinCE\WinCERuntime")
        self.assertEqual(registry.find("parm[@name='Version']").get("value"), "@VERSION@")
        self.assertEqual(registry.find("parm[@name='TlsAbi']").get("value"), "1")

    def test_browser_owns_only_app_files_and_programs_shortcut(self):
        root = installer("browser")
        self.assertEqual(files(root), {
            ("%InstallDir%", "wince-browser.exe"): "browser.001",
            ("%InstallDir%", "home.html"): "browser.002",
            ("%InstallDir%", "licenses.txt"): "browser.003",
        })
        programs = root.find("characteristic[@type='FileOperation']/characteristic[@type='%CE11%']")
        link = programs.find("characteristic[@type='WinCE Browser.lnk']")
        source = link.find("characteristic[@type='Shortcut']/parm[@name='Source']")
        self.assertEqual(source.get("value"), r"%InstallDir%\wince-browser.exe")
        self.assertIsNone(root.find("characteristic[@type='Registry']"))
        for name in ("runtime", "browser"):
            install = installer(name).find("characteristic[@type='Install']")
            self.assertEqual(install.find("parm[@name='InstallPhase']").get("value"), "install")
            self.assertEqual(install.find("parm[@name='OSVersionMin']").get("value"), "5.2")
            self.assertEqual(install.find("parm[@name='NumFiles']").get("value"), "3")
        self.assertNotEqual(
            installer("runtime").find("characteristic/parm[@name='AppName']").get("value"),
            root.find("characteristic/parm[@name='AppName']").get("value"),
        )


if __name__ == "__main__":
    unittest.main()
