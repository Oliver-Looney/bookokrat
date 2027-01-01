"""Build an extractor from a disposable copy of the fork baseline."""
from pathlib import Path
import os
import subprocess
import tempfile
import shutil
import sys

here = Path(__file__).resolve().parent
root = Path(subprocess.check_output(['git', 'rev-parse', '--show-toplevel'], text=True).strip())
target = Path(os.environ.get('EXTRACT_TARGET', here / 'target')).resolve()
with tempfile.TemporaryDirectory() as temp:
    source = Path(temp)
    archive = subprocess.Popen(['git', 'archive', '8a9923f'], cwd=root, stdout=subprocess.PIPE)
    subprocess.run(['tar', '-xf', '-', '-C', source], stdin=archive.stdout, check=True)
    assert archive.wait() == 0
    app = source / 'src/main_app.rs'
    text = app.read_text()
    for fmt in ['pdf', 'djvu']:
        method = f'extract_{fmt}_search_pages'
        original = f'fn {method}(\n        &self,'
        assert original in text
        text = text.replace(original, f'pub(crate) fn {method}(')
        text = text.replace(f'self.{method}(', f'Self::{method}(')
    app.write_text(text)
    shutil.copy(here / 'extract.rs', source / 'src/extract_fixture.rs')
    with (source / 'src/lib.rs').open('a') as lib:
        lib.write('\npub mod extract_fixture;\n')
    (source / 'src/main.rs').write_text('''
fn main() {
    let mut args = std::env::args_os().skip(1).map(std::path::PathBuf::from);
    while let Some(input) = args.next() {
        bookokrat::extract_fixture::extract(&input, &args.next().unwrap()).unwrap();
    }
}
''')
    subprocess.run(['cargo', 'build', '--locked', '--release', '--bin', 'bookokrat'],
                   cwd=source, env=dict(os.environ, CARGO_TARGET_DIR=str(target)), check=True)
    shutil.copy(target / 'release/bookokrat', here / 'extract')
