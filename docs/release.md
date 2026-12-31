# 验收与发行

首次构建按 README 操作。CI 在推送和拉取请求时执行离线测试、Rust 测试、Clippy、绑定生成、三 ABI 编译、Android Lint、调试包归档与模拟器测试。归档是调试包，正式版签名需保存在发布者控制的环境。

## 发行前验收

- Android 9 和当前系统各执行一次全新安装、旋转和重启。核查系统深浅色、动态配色、字号、输入法和抽屉。
- 使用 tests/card.png、tests/v2.png 和 samples 中的 JSON 验证导入、未知字段、书签、搜索、分支及多存档。
- 先走本地演示，再连接两个授权的兼容服务。检查 SSE 分片、停止、断网、推演出错、重试、跳过与排队。
- 建立 150 条以上对话，查询最早的铜钥匙记忆，核对来源和已知范围。切换候选、编辑和隐藏历史后核验物品、关系和脚本变量。
- 拒绝脚本授权、拒绝网站、撤销已授权网站、切换存档，运行 connectedDebugAndroidTest。正式发行前需真机核实 WebView 权限边界。
- 导出 JSON，检查不含连接密钥，恢复后核对每个存档和设置。损坏的备份应中止事务。
- 在干净工作区按锁文件构建。运行 `bash scripts/verify-apk.sh` 验证 APK 签名、包名、入口、版本、最低系统要求、样例资源、三种架构和 64 位库的 16 KiB 页对齐。

- 使用 v2 旧库验证备份、迁移及异常回滚。检查原文件字节、兼容导出重导入、无 originals 的旧备份恢复、按存档选择扩展与撤销写入许可。
- 对照工作台预览核验世界书递归、分词、未命中原因、示例插入及显示正则不改写原消息。

## GitHub 与 F-Droid

仓库名 NativeTavern。发布前核对 gh auth status 的个人账号、远端和待提交文件。版本唯一来源为 Cargo.toml。只在获得授权后向预期个人账号公开推送。工作流不自动发布签名包。

F-Droid 源码构建准备使用 JDK 17、Gradle 8.11.1、Android 35、NDK 27.2.12479018、Rust stable、libclang-dev、cargo-ndk 3.5.4。构建前执行 scripts/native.sh，Gradle 子工程 android/app，任务 assembleRelease，输出 android/app/build/outputs/apk/release/app-release-unsigned.apk。源码构建不得使用已打包的本地共享库。提交收录前需核验 JNA 原生二进制来源、工具链离线可用性、动态脚本、按卡联网、第三方模型数据披露和最新 F-Droid 政策。当前没有收录结论。
