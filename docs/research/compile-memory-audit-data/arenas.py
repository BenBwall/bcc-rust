# Resident MiB per arena class at each checkpoint of a memory trace
# (BCC_MEMORY_TRACE=1 on a build with --features memory-trace), as a
# Markdown table, one row per checkpoint in the order the trace printed
# them, so a trace of several units keeps every unit's rows.
# usage: python3 -I arenas.py TRACE_FILE
import sys, re, collections
# An arena is named by the file that created it; a large block by its arena.
cls = [('driver/job.rs', 'translation unit'), ('semantic_analysis.rs', 'semantic scratch'),
       ('pipeline/stages.rs', 'preprocessing'), ('src/pipeline.rs', 'parse'),
       ('runtime/construction.rs', 'macro expansion'), ('cli/code_generation.rs', 'IR'),
       ('pipeline/middle_end.rs', 'middle-end scratch'), ('SourceVector', 'provenance vectors'),
       ('token::Token', 'token array'), ('ExternalDeclaration', 'parsed roots')]
rows = []
for l in open(sys.argv[1]):
    m = re.match(r'memory-trace (.*?): rss (\d+) KiB, peak (\d+) KiB, heap (\d+) KiB', l)
    if m:
        row = collections.Counter(rss=int(m.group(2)), peak=int(m.group(3)))
        row['C heap'] = int(m.group(4))
        rows.append((m.group(1), row))
        continue
    m = re.match(r'\s+region\s+(\d+) KiB committed\s+(\d+) KiB resident\s+(.*)', l)
    if m and rows:
        label = m.group(3)
        name = next((n for key, n in cls if key in label), 'other regions')
        rows[-1][1][name] += int(m.group(2))
cols = ['rss', 'peak', 'translation unit', 'semantic scratch', 'preprocessing', 'macro expansion', 'parse',
        'provenance vectors', 'token array', 'IR', 'middle-end scratch', 'other regions', 'C heap']
print('| Checkpoint | ' + ' | '.join(cols) + ' |')
print('| --- |' + ' ---: |' * len(cols))
for name, row in rows:
    print(f'| {name} | ' + ' | '.join(f"{row[x] / 1024:.0f}" for x in cols) + ' |')
