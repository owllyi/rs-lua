# rs-lua 分支整理记录

整理前 20 条远端分支，保留 9 条。以下为整理前的固定提交，归档分支后续增加本记录。所有撤销的名称都可以从完整克隆恢复。

| 原分支 | 整理前提交 | 保留位置 |
|---|---|---|
| `archive/v6-v12` | [2725a12c9c988cbe885288585beb7b0bbe817949](https://github.com/owllyi/rs-lua/commit/2725a12c9c988cbe885288585beb7b0bbe817949) | 保留 |
| `backup/v6-before-fusion` | [b42d675a2cde8417a1d17c489a76230d2fb53603](https://github.com/owllyi/rs-lua/commit/b42d675a2cde8417a1d17c489a76230d2fb53603) | 已归入 `research/v65-fusion` |
| `baseline/v5.0` | [7c858c91a61d19515eeeeab47cc07eac9f15f190](https://github.com/owllyi/rs-lua/commit/7c858c91a61d19515eeeeab47cc07eac9f15f190) | 保留 |
| `integrate/frame-ownership-194` | [476ecfb7c9569815d88300ca43eae3481887464a](https://github.com/owllyi/rs-lua/commit/476ecfb7c9569815d88300ca43eae3481887464a) | 保留 |
| `integration/v6-rc` | [bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7](https://github.com/owllyi/rs-lua/commit/bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7) | 已归入 `main` |
| `main` | [ac707d4e7646bf032480ac3a63254bcfd0b0525e](https://github.com/owllyi/rs-lua/commit/ac707d4e7646bf032480ac3a63254bcfd0b0525e) | 保留 |
| `perf/stdlib` | [f7bd007c0dceadc809a567b5c30000f62a655d86](https://github.com/owllyi/rs-lua/commit/f7bd007c0dceadc809a567b5c30000f62a655d86) | 已归入 `main` |
| `perf/v10.1` | [8b2cea22d73e54aa42ea924f474fa91ffd15e614](https://github.com/owllyi/rs-lua/commit/8b2cea22d73e54aa42ea924f474fa91ffd15e614) | 已归入 `main` |
| `research/v11` | [09e398f3b0ecde3ceb35f6ebeaebfdde9107e517](https://github.com/owllyi/rs-lua/commit/09e398f3b0ecde3ceb35f6ebeaebfdde9107e517) | 保留 |
| `research/v12` | [36e7bc4abb20670ef1a1a1fd8b5fee9b5ad6e878](https://github.com/owllyi/rs-lua/commit/36e7bc4abb20670ef1a1a1fd8b5fee9b5ad6e878) | 保留 |
| `research/v6-dispatch-dependencies` | [c36688b0811c890642500f0cb920929f3ef78fda](https://github.com/owllyi/rs-lua/commit/c36688b0811c890642500f0cb920929f3ef78fda) | 已归入 `research/v65-fusion` |
| `research/v6-execution-boundary` | [c0ac255c52cb325b48a2b8e7669c53607bb39abf](https://github.com/owllyi/rs-lua/commit/c0ac255c52cb325b48a2b8e7669c53607bb39abf) | 已归入 `research/v6-stack-transfer` |
| `research/v6-stack-transfer` | [ef2682a41f43c803030a54cf004c0b3dc7fc9b99](https://github.com/owllyi/rs-lua/commit/ef2682a41f43c803030a54cf004c0b3dc7fc9b99) | 保留 |
| `research/v61-coroutine-boundary` | [610cd02eb53ffc9588af784afa7d71e88b1454ec](https://github.com/owllyi/rs-lua/commit/610cd02eb53ffc9588af784afa7d71e88b1454ec) | 已归入 `research/v65-fusion` |
| `research/v62-cost-study` | [b42d675a2cde8417a1d17c489a76230d2fb53603](https://github.com/owllyi/rs-lua/commit/b42d675a2cde8417a1d17c489a76230d2fb53603) | 已归入 `research/v65-fusion` |
| `research/v65-fusion` | [cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32](https://github.com/owllyi/rs-lua/commit/cc5e3ed96f95e1fb2559ff5a834ab9c5d6db8a32) | 保留 |
| `research/v7` | [792323f632990ae8c85435191ce8d6a87b23a59d](https://github.com/owllyi/rs-lua/commit/792323f632990ae8c85435191ce8d6a87b23a59d) | 已归入 `research/v9` |
| `research/v8` | [79da01f142caa7a33be7116b0f9b7f615765c974](https://github.com/owllyi/rs-lua/commit/79da01f142caa7a33be7116b0f9b7f615765c974) | 已归入 `research/v9` |
| `research/v9` | [85cc6f916eeac8daf33bb8f387c82a0d3f5e0ef2](https://github.com/owllyi/rs-lua/commit/85cc6f916eeac8daf33bb8f387c82a0d3f5e0ef2) | 保留 |
| `test/portable-lua-suite` | [5a6f6dccd2625ab2ea240f825403deafbdecdb79](https://github.com/owllyi/rs-lua/commit/5a6f6dccd2625ab2ea240f825403deafbdecdb79) | 已归入 `main` |

保留 main、统一档案、V5 冻结基线、独立的帧所有权研究、两条 V6 研究线、V9 历史索引、V11 研究及 V12 复盘。V12 虽已包含在统一档案中，仍保留原研究入口。

恢复示例（完整克隆后仅创建本地分支）

```sh
git branch research/v7 792323f632990ae8c85435191ce8d6a87b23a59d
```
