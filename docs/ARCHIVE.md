# rs-lua｜V6–V12 研究档案索引

本分支 `archive/v6-v12` 从 `research/v12` 的 `36e7bc4` 建立，集中保存研究材料。生产代码留在 main，归档时的对照是 `ac707d4`。所有结果均为历史测量。早期报告中的“当前”“下一步”仅限于当时阶段。

**先读 [V6–V12.2 全面复盘与暂停决定](v12/RETROSPECTIVE.md)，再读 [rs-lua-next 独立项目交接](rs-lua-next.md)。** 旧项目继续暂停。新项目尚属提案。

## 分支和关键结论

下表使用实验当时的分支名。清理后的保留位置及恢复用提交号见[分支整理记录](BRANCHES.md)。

| 阶段 | Git 定位 | 阅读入口 |
|---|---|---|
| V6 | integration/v6-rc、backup/v6-before-fusion、research/v6-*、research/v61-*、research/v62-*、research/v65-* | [V6 集成版](https://github.com/owllyi/rs-lua/tree/bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7) |
| V7、V8、V9 | research/v7、research/v8、research/v9 | [V6–V9.7 历史索引](https://github.com/owllyi/rs-lua/blob/85cc6f916eeac8daf33bb8f387c82a0d3f5e0ef2/docs/VM-HISTORY.md) |
| V10 | perf/stdlib（f7bd007）、perf/v10.1（8b2cea2，含 V10.2）、main（ac707d4） | [V10 分阶段说明](archive/V10.md) |
| V11 | [research/v11 固定提交](https://github.com/owllyi/rs-lua/tree/09e398f3b0ecde3ceb35f6ebeaebfdde9107e517/docs/v11) | [决策](archive/v116/DECISION.md) · [最终隔离试验](archive/v117/RESULT.md) |
| V12 | [research/v12 固定提交](https://github.com/owllyi/rs-lua/tree/36e7bc4abb20670ef1a1a1fd8b5fee9b5ad6e878/docs/v12) | [初轮](v12/RESULT.md) · [单项](v12/FOLLOWUP.md) · [组合](v12/COMBO.md) |

## 实验记录

- [四方对照](archive/four/README.md) · [原始时间](archive/four/data/time.csv) · [OmniLua 机制拆分](archive/step8/report.md) · [objects、pool、AST 追踪](archive/deep/findings.md)
- [V11 审查](archive/v11-review/review.md) · [V12 设计](archive/V12-design.md) · [覆盖与预算](archive/v12-design/EVIDENCE.md) · [独立审查](archive/review12/max-review.md)
- [V12.0](archive/v120/) · [V12.1](archive/v121/) · [V12.2](archive/v122/) · [最终复测](archive/v122/confirm-summary.csv)

## 恢复与范围

1. 以完整克隆获取各分支。在本分支仓库根运行 `sha256sum -c docs/ARCHIVE.sha256`，校验本次汇集的文件、交接稿、索引与 V12 记录。历史报告中自带的哈希可能针对未打包的构建物或路径替换前的文件。
2. [worktrees](archive/worktrees/) 按实验目录保存原 HEAD 和未提交差异。46 份 rs-lua 工作树补丁之外，另有三份 OmniLua 研究差异，后者对应 [ianm199/omnilua](https://github.com/ianm199/omnilua) 的 d3903c3，分别附 MIT 许可。请在正确仓库为对应 HEAD 建独立工作树，先用 git apply --check 检查单份 changes.patch。各候选互为替代，不按目录顺序累加。
3. [copies](archive/copies/) 保存早期无 Git 元数据的源码副本相对指定 BASE 的差异。BASE 是恢复参照，不声称它就是副本的原始提交。v101/lean 另有随附测试。各阶段目录下另存当时导出的补丁，可能与工作树差异重叠。补丁数量不等于独立实验数。
4. 收录报告、原始和派生表格、脚本、测试输入、日志、校验摘要及补丁。公开版用 /lab 等示例路径替换本机位置，脚本仅作研究记录，运行前须核实依赖、路径和输出位置。完整第三方源码和依赖包、工具链、构建缓存、可执行文件、临时生成的样本、重复压缩包和本机私有配置不在公开归档内。第三方版本见四方对照说明及 [依赖摘要](archive/stdlib-audit/pack-sha256.txt)。
5. [早期交接核验](archive/evidence/history.txt) 记录了一个历史缺口。V6 索引中 a314da5、ce1c9c0、66dd1df 分别对应恢复旧查找、游标和边界的消融，53a4476、a49b778 对应寄存器范围验证和索引证明试验。五项均仅有本地短哈希及历史描述。当前完整克隆没有这些对象，GitHub 查询也未找到。恢复原提交需要旧环境 Git 对象或其备份，不能据描述重新创建同一提交。
