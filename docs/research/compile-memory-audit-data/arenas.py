# Resident MiB per arena class at each checkpoint of a memory trace
# (BCC_MEMORY_TRACE=1 on a build with --features memory-trace), as a
# Markdown table. usage: python3 -I arenas.py TRACE_FILE
import sys, re, collections
# Summarize resident KiB per arena class at each checkpoint of a trace file.
cls = [('job.rs:71', 'translation unit'), ('semantic_analysis.rs:', 'semantic scratch'), ('stages.rs:70', 'preprocessing'),
       ('pipeline.rs:10', 'parse'), ('construction.rs:182', 'macro expansion'), ('code_generation.rs:13', 'IR'),
       ('middle_end.rs:171', 'middle-end scratch'), ('SourceVector', 'provenance vectors'), ('token::Token', 'token array'),
       ('ExternalDeclaration', 'parsed roots')]
rows = collections.OrderedDict(); order = []
cur = None
for l in open(sys.argv[1]):
    m = re.match(r'memory-trace (.*?): rss (\d+) KiB, peak (\d+) KiB, heap (\d+) KiB', l)
    if m:
        cur = m.group(1); rows[cur] = collections.Counter(); rows[cur]['rss'] = int(m.group(2)); rows[cur]['peak'] = int(m.group(3)); rows[cur]['C heap'] = int(m.group(4)); continue
    m = re.match(r'\s+region\s+(\d+) KiB committed\s+(\d+) KiB resident\s+(.*)', l)
    if m and cur:
        label = m.group(3); name = 'other regions'
        for key, n in cls:
            if key in label: name = n; break
        rows[cur][name] += int(m.group(2))
cols = ['rss', 'peak', 'translation unit', 'semantic scratch', 'preprocessing', 'macro expansion', 'parse', 'provenance vectors', 'token array', 'IR', 'middle-end scratch', 'other regions', 'C heap']
print('| Checkpoint | ' + ' | '.join(cols) + ' |'); print('| --- |' + ' ---: |' * len(cols))
for k, c in rows.items():
    print(f'| {k} | ' + ' | '.join(f"{c[x]/1024:.0f}" for x in cols) + ' |')
