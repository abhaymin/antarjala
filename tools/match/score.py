#!/usr/bin/env python3
"""Scores each screenshot against its board: for every probe point, does the app's pixel
match the board's pixel (each channel within the probe's tolerance)?
   tools/match/score.py [board ...]      boards default to every probes/<board>.tsv
Probe lines: x y [tolerance] [note]. Only the window's own parts are probed, never page text."""
import os, subprocess, sys
M = os.path.dirname(os.path.abspath(__file__)); B = os.path.join(M, '..', '..', 'design', 'boards')
def pixel(png, x, y):
    out = subprocess.run(['convert', png, '-format', f'%[hex:p{{{x},{y}}}]', 'info:'], capture_output=True, text=True).stdout.strip()
    return tuple(int(out[i:i+2], 16) for i in (0, 2, 4)) if len(out) >= 6 else None
def render(board):
    png = os.path.join(M, 'shots', f'{board}-board.png')
    if not os.path.exists(png):
        html = os.path.join(M, 'shots', f'{board}.html')
        src = open(os.path.join(B, f'{board}.dc.html')).read()
        helmet = src.split('<helmet>')[1].split('</helmet>')[0]; body = src.split('</helmet>')[1].split('</x-dc>')[0]
        open(html, 'w').write(f'<!doctype html><html><head><meta charset="utf-8">{helmet}</head><body>{body}</body></html>')
        subprocess.run(['chromium', '--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--window-size=1280,820',
                        '--virtual-time-budget=4000', f'--screenshot={png}', 'file://' + html], capture_output=True)
    return png
boards = sys.argv[1:] or sorted(f[:-4] for f in os.listdir(os.path.join(M, 'probes')) if f.endswith('.tsv'))
os.makedirs(os.path.join(M, 'shots'), exist_ok=True)
for board in boards:
    probes = [l.split(None, 3) for l in open(os.path.join(M, 'probes', f'{board}.tsv')) if l.strip() and not l.startswith('#')]
    ref = render(board)
    for port in ('rs', 'v'):
        shot = os.path.join(M, 'shots', f'{board}-{port}.png')
        if not os.path.exists(shot): continue
        fails = []
        for p in probes:
            x, y = int(p[0]), int(p[1]); tol = int(p[2]) if len(p) > 2 else 6
            a, b = pixel(ref, x, y), pixel(shot, x, y)
            if not a or not b or any(abs(i - j) > tol for i, j in zip(a, b)):
                fails.append(f'  {x},{y} {p[3].strip() if len(p) > 3 else ""}: board #{"%02x%02x%02x" % a} app #{"%02x%02x%02x" % b}')
        print(f'{board:12} {port:2}  {len(probes) - len(fails):3} / {len(probes)}')
        if '-v' in os.environ.get('SCORE', ''): print('\n'.join(fails))
