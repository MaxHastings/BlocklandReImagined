import io,json,os,subprocess,sys,tempfile,unittest
from boundary import bounded, replace_text
from pathlib import Path
import import_events as compiler

class ImportTests(unittest.TestCase):
    def test_literal_registrations_reject_expressions(self):
        self.assertEqual(compiler.strings('"Self fxDTSBrick" TAB "Player Player"'),['Self fxDTSBrick','Player Player'])
        with self.assertRaises(ValueError):compiler.strings('"safe" @ evil()')

    def test_bounded_bytes_and_replacing_hardlinked_report(self):
        self.assertEqual(bounded(io.BytesIO(b'abc'),3),b'abc')
        with self.assertRaises(ValueError):bounded(io.BytesIO(b'abcd'),3)
        with tempfile.TemporaryDirectory() as tmp:
            source=Path(tmp)/'source';source.write_bytes(b'original')
            report=Path(tmp)/'report'
            os.link(source,report)
            replace_text(report,'report')
            self.assertEqual(source.read_bytes(),b'original')
            self.assertEqual(report.read_text(),'report')

    def test_optimized_mode_refuses_source_output_and_false_verification(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);source=root/'source';(source/'Add-Ons').mkdir(parents=True)
            core=root/'core.cs';core.write_text('// no registrations')
            ui=root/'ui.json';ui.write_text('{"data":{"event_tables":{"inputs":[],"outputs":[]}}}')
            scripts=Path(__file__).parent
            forbidden=source/'forbidden'
            for flags in ([],['-O']):
                cmd=[sys.executable,*flags,str(scripts/'import_events.py'),str(source),str(core),str(forbidden)]
                result=subprocess.run(cmd,capture_output=True)
                self.assertNotEqual(result.returncode,0)
                self.assertFalse(forbidden.exists())
            fake=root/'fake';fake.mkdir()
            (fake/'catalog.json').write_text(json.dumps({"schema_version":1,"inputs":[],"outputs":[],"sources":[],"scope":{"scanned_packages":[]}}))
            result=subprocess.run([sys.executable,'-O',str(scripts/'verify_catalog.py'),str(fake),str(source),str(core),str(ui),str(root/'report.json')],capture_output=True)
            self.assertNotEqual(result.returncode,0)
            self.assertFalse((root/'report.json').exists())

if __name__=='__main__':unittest.main()
