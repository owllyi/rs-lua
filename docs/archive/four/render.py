import csv,html
from pathlib import Path
def get(key):
 return {r['case']:r for r in csv.DictReader(open('data/'+key+'_ms.csv'))}
a,b=get('cpu'),get('wall')
hosts=['C','rs','rust','omni']
names=['C Lua','rs-lua','rust-lua','omniLua']
out=['''<!doctype html><html lang=zh-CN><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>Lua 5.5 · 四方实测</title>
<style>body{max-width:950px;margin:40px auto;padding:0 14px;font:16px/1.6 system-ui;color:#163348}small,p{color:#4a6578}b{color:#007366}table{border-collapse:collapse;width:100%;font-size:14px;font-variant-numeric:tabular-nums}td,th{text-align:right;padding:8px 5px;border-bottom:1px solid #dfe8eb}td:first-child,th:first-child{text-align:left}th{background:#153750;color:white;position:sticky;top:0}.best{color:#006957;background:#d9f4e9;font-weight:bold}h2{margin-top:38px}div{overflow:auto}summary{cursor:pointer}pre{white-space:pre-wrap;font:14px/1.8 system-ui}</style>
<b>RS-LUA · BENCHMARKS &nbsp; / &nbsp; LUA 5.5</b><h1>四方解释器实测</h1><p>36 项负载 · 4 批 × 6 轮 · 5,184 条计时<br>同一行以 C Lua 为 1.000，数值越低越快。绿色表示该行最低值，微小差距可能来自噪声。</p>''']
def table(title,rows):
 out.append('<h2>'+title+'</h2><div><table><thead><tr><th>用例 / 组别</th>'+''.join('<th>'+h+'</th>' for h in names)+'</tr></thead><tbody>')
 for label,vals in rows:
  out.append('<tr><td>'+label+'</td>'+''.join('<td class="'+('best' if v==min(vals) else '')+'">'+format(v,'.3f')+'</td>' for v in vals)+'</tr>')
 out.append('</tbody></table></div>')
def row(d,k,label):return label,[float(d[k][h]) for h in hosts]
groups={'core24':'核心 24','libraries8':'外部库 8','stress4':'压力 4','all36':'全部 36 等权'}
for d,title in [(a,'进程 CPU 时间'),(b,'墙钟时间复核')]:
 table(title,[row(d,'group_'+k,v) for k,v in groups.items()])
table('核心 24 项分批核对',[(f'第 {j} 批 · CPU {cpu}',[1]+[float(a['group_core24'][h+'_'+str(j)]) for h in hosts[1:]]) for j,cpu in enumerate([2,3,3,2],1)])
for name,cat in [('核心业务','core'),('外部库','libraries'),('压力','stress')]:
 table(name+' · CPU 时间',[row(a,k,k) for k,r in a.items() if not k.startswith('group_') and (r['category'] if r['category'] in ('libraries','stress') else 'core')==cat])
out.append('<h2>口径及复现</h2><pre>'+html.escape(Path('README.md').read_text())+'</pre></html>')
Path('Lua-comparison.html').write_text(''.join(out))
