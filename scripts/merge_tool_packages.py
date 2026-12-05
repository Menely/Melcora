"""Объединение платформенных пакетов после успешных задач Actions."""
import datetime
import json
import shutil
import sys
from pathlib import Path

source, target = map(Path, sys.argv[1:])
target.mkdir(parents=True, exist_ok=True)
generated_at = datetime.datetime.now(datetime.timezone.utc).isoformat()
manifest = {
    'schema_version': 1,
    'generated_at': generated_at,
    'repository': 'Menely/Melcora',
    'packages': [],
}
reports = [
    '# Последний успешный запуск инструментов Melcora',
    '',
    f'- **Последний запуск (UTC):** `{generated_at}`',
    '',
]
for root in sorted(source.iterdir()):
    part = json.loads((root / 'manifest.json').read_text(encoding='utf-8'))
    manifest['packages'].extend(part['packages'])
    report_path = root / 'report.md'
    if report_path.is_file():
        reports.append(report_path.read_text(encoding='utf-8'))
    for archive in root.glob('*.zip'):
        shutil.copy2(archive, target / archive.name)
if not manifest['packages']:
    raise SystemExit('Нет пакетов для публикации')
(target / 'manifest.json').write_text(
    json.dumps(manifest, ensure_ascii=False, indent=2),
    encoding='utf-8',
)
(target / 'report.md').write_text('\n'.join(reports), encoding='utf-8')
