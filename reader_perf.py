"""Interleave two release builds in fresh POSIX PTYs. Times end at output, before painting."""
import fcntl
import math
import os
from pathlib import Path
import pty
import re
import select
import shutil
import statistics
import struct
import sys
import tempfile
import termios
import time
import zipfile


def make_epub(path, count):
    text = '<p>The reader follows a <strong>small</strong> example with text and a reference to the next chapter. The passage is repeated to allow consistent measurements.</p>'
    chapter = ('<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Chapter</title></head>'
               '<body><p>VisibleMarker</p>' + text * 80 + '</body></html>')
    with zipfile.ZipFile(path, 'w', compression=zipfile.ZIP_DEFLATED) as book:
        book.writestr('mimetype', 'application/epub+zip', compress_type=zipfile.ZIP_STORED)
        book.writestr('META-INF/container.xml', '''<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
        <rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>''')
        manifest = ''
        spine = ''
        for i in range(count):
            book.writestr(f'p{i}.xhtml', chapter)
            manifest += f'<item id="p{i}" href="p{i}.xhtml" media-type="application/xhtml+xml"/>'
            spine += f'<itemref idref="p{i}"/>'
        book.writestr('content.opf', f'''<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
        <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Probe</dc:title>
        <dc:identifier id="id">probe</dc:identifier><dc:language>en</dc:language></metadata>
        <manifest>{manifest}</manifest><spine>{spine}</spine></package>''')


def read(fd, pattern, timeout=10):
    start = time.monotonic()
    data = b''
    while select.select([fd], [], [], max(0, start + timeout - time.monotonic()))[0]:
        chunk = os.read(fd, 65536)
        if not chunk:
            break
        for query, answer in [(b'\x1b[16t', b'\x1b[6;20;10t'), (b'\x1b[14t', b'\x1b[4;800;1200t'),
                              (b'\x1b[c', b'\x1b[?62;4c'), (b'\x1b[5n', b'\x1b[0n')]:
            if query in chunk:
                os.write(fd, answer)
        data = (data + chunk)[-80000:]
        if pattern and re.search(pattern, data):
            return (time.monotonic() - start) * 1000
        if time.monotonic() - start >= timeout:
            break
    if pattern:
        raise RuntimeError(f'Missing marker {pattern}')


def run(binary, source):
    with tempfile.TemporaryDirectory() as d:
        epub = source.isdigit()
        path = Path(d) / ('test.epub' if epub else 'test' + Path(source).suffix)
        if epub:
            make_epub(path, int(source))
        else:
            shutil.copyfile(source, path)
        pid, fd = pty.fork()
        if not pid:
            os.chdir(d)
            fcntl.ioctl(1, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 120, 1200, 800))
            os.execve(binary, [binary, '--test-mode', path.name],
                      dict(HOME=d, TERM='xterm-256color', TERM_PROGRAM='WezTerm',
                           COLORTERM='truecolor', PATH=os.environ['PATH'], LANG='en_US.UTF-8',
                           TMPDIR=d, XDG_CONFIG_HOME=d+'/config', XDG_DATA_HOME=d+'/data',
                           XDG_CACHE_HOME=d+'/cache'))
        try:
            if epub:
                return [read(fd, b'VisibleMarker')]
            read(fd, b'1337;File=|\x1b_G')
            read(fd, None, .45)
            os.write(fd, b' f')
            popup = read(fd, b'Search Book|Enter:Search')
            os.write(fd, b'the')
            typed = read(fd, b'the')
            os.write(fd, b'\r')
            results = read(fd, rb'\(line [0-9]+')
            return [popup, popup + typed, popup + typed + results]
        finally:
            os.close(fd)
            try:
                os.kill(pid, 9)
            except ProcessLookupError:
                pass
            os.waitpid(pid, 0)


if __name__ == '__main__':
    before, after, count, *sources = sys.argv[1:]
    for source in sources:
        samples = {before: [], after: []}
        for i in range(int(count)):
            for binary in ([before, after] if i % 2 == 0 else [after, before]):
                samples[binary].append(run(str(Path(binary).resolve()), source))
        for binary, trials in samples.items():
            for values in zip(*trials):
                print(source, binary, 'median/p95 ms', round(statistics.median(values), 2),
                      round(sorted(values)[math.ceil(len(values) * .95) - 1], 2), flush=True)
