#!/usr/bin/env python3
"""Every text of window/main.m has a German one, with the same placeholders, and
there are no others. usage: scripts/check_window_strings.py"""
import pathlib, re, sys

window = pathlib.Path(__file__).resolve().parent.parent / 'window'
source = (window / 'main.m').read_text(encoding='utf-8')
menus = source[source.index('applicationDidFinishLaunching'):]
used = set(re.findall(r'L\(@"((?:[^"\\]|\\.)*)"\)', source)) | set(re.findall(r'@\[ @"([^"]+)", @"\w+:"', menus))
german = dict(re.findall(r'^"((?:[^"\\]|\\.)*)" = "((?:[^"\\]|\\.)*)";$',
                         (window / 'de.lproj/Localizable.strings').read_text(encoding='utf-8'), re.M))
same = {'OK'}
wrong = [f'no German: {k}' for k in used - german.keys() - same] + [f'not used: {k}' for k in german.keys() - used]
wrong += [f'placeholders differ: {k}' for k, v in german.items() if k.count('%@') != v.count('%@')]
print('\n'.join(sorted(wrong)) or f'{len(used)} texts, all in German')
sys.exit(bool(wrong))
