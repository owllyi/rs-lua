"""Read one approved question at a time. Only staged evidence advances it."""
import subprocess
import sys


def git(*args):
    return subprocess.check_output(['git', *args]).decode()


def require(ok, msg):
    if not ok:
        sys.exit(msg)


plan = 'docs/v7/PLAN.md'
log = 'docs/v7/log.tsv'
steps = [s.split(' ', 2)[1:] for s in git('show', 'HEAD:' + plan).splitlines()
         if s.startswith('## P')]
history = git('show', 'HEAD:' + log)
verify = sys.argv[1:] == ['verify']
require(verify or len(sys.argv) == 1, '用法 check.py [verify]')
if verify:
    staged = git('show', ':' + log)
    require(staged.startswith(history) and staged.endswith('\n') and
            staged.count('\n') == history.count('\n') + 1, '每轮只追加一条记录')
    history = staged

index = tries = minutes = 0
seen = set()
for row in history.splitlines()[1:]:
    require(index < len(steps) and tries < 2 and minutes < 120, '已结束或暂停，需复盘')
    fields = row.split('\t')
    require(len(fields) == 5, '需要五列')
    task, decision, spent, proof, impact = fields
    require(task == steps[index][0], '偏离当前阶段')
    require(spent.isdecimal() and int(spent) > 0 and impact.strip(), '缺耗时或影响')
    require(proof.startswith('docs/v7/' + task + '/') and proof.endswith('.md')
            and proof not in seen and '..' not in proof, '需要本轮新证据')
    seen.add(proof)
    tries += 1
    minutes += int(spent)
    require(decision in ('未决', '通过', '否决', '停止'), '结论无效')
    if decision == '停止':
        tries = 2
    elif minutes < 120 and decision in ('通过', '否决'):
        require(decision == '通过' or task in ('P1.1', 'P1.2', 'P1.3', 'P1.4'), '关键关口未通过，请记录停止')
        index += 1
        tries = minutes = 0

if verify:
    files = set(git('diff', '--cached', '--no-renames', '--name-only', '-z').split('\0')[:-1])
    require(proof in files and git('diff', '--cached', '--diff-filter=A',
            '--name-only', '--', proof).strip() == proof, '证据必须新增')
    report = git('show', ':' + proof)
    for key in ['预测', '观测', '总目标影响', '下一步']:
        require(any(s.startswith(key + ' ') and s[len(key):].strip()
                    for s in report.splitlines()), '缺少 ' + key)
    if task == 'P2' and decision == '通过':
        for key in ('High 独立复核通过 ', '用户确认 '):
            require(any(s.startswith(key) and s[len(key):].strip() for s in report.splitlines()),
                    '缺依据 ' + key)
    allowed = ('tools/v7/' + task + '/',)
    if task == 'P3':
        require(git('branch', '--show-current').strip() == 'research/v7-impl', '需独立实现分支')
        allowed += ('src/', 'tests/')
    for path in files - {log, proof}:
        require(path.startswith(allowed), '越界 ' + path)
    git('diff', '--cached', '--check')

print('目标 解释完整 VM 相对 C Lua 的耗时差距，先 ≤1.10，再 ≤1.05')
if index == len(steps):
    print('结束，等待合并决策')
else:
    print(*steps[index], f'已用 {tries}/2 轮 {minutes}/120 分钟')
    if tries >= 2 or minutes >= 120:
        print('暂停，先复盘')
        sys.exit(0 if verify else 1)
