"""Compare coroutine transfers and collection phases on three executables."""
import csv
import statistics
import subprocess
import sys

reference, baseline, candidate, output = sys.argv[1:]
hosts = [('c', reference), ('before', baseline), ('after', candidate)]
with open(output, 'x', newline='') as f:
    writer = csv.writer(f, lineterminator='\n')
    writer.writerow(['case', 'round', 'host', 'cpu_ms'])
    for case in ('single', 'pair', 'wrap', 'gc'):
        args = ['tests/gc_cost.lua'] if case == 'gc' else ['tests/resume_cost.lua', case]
        labels = ['allocation', 'live', 'dead'] if case == 'gc' else [case]
        data = {label: {name: [] for name, _ in hosts} for label in labels}
        for i in range(18):
            order = hosts[i%3:] + hosts[:i%3]
            for name, exe in order[::1 if i%2 else -1]:
                row = subprocess.check_output([exe, '-E', *args], text=True, timeout=30).split()
                for label, value in zip(labels, row if case=='gc' else row[1:], strict=True):
                    ms = round(float(value)*1000, 3)
                    writer.writerow([label, i, name, ms])
                    data[label][name].append(ms)
        for label, samples in data.items():
            print(label, *(round(statistics.median(v), 4) for v in samples.values()))
