# NativeTavern

以 Android 9+ 为首发平台的原生 AI 角色扮演客户端。Rust 负责存档、提示词、模型请求和世界状态，Kotlin 与 Jetpack Compose 提供简体中文界面。本地优先，无需注册、Node.js 或本地服务器。许可证为 GPL-3.0-or-later。

**0.3.0 开发预览**。新增带版本的实体组件规则、按候选生效的变量记录和纠错工具。可以离线体验，真实模型、实体设备和第三方扩展仍需分别验证。

## 安装调试版

在 [GitHub Actions](https://github.com/2892541261h-ctrl/NativeTavern/actions/workflows/build.yml) 中打开 main 分支最近一次通过的构建，登录后在 Artifacts 下载 NativeTavern-debug。解压后安装 `android/app/build/outputs/apk/debug/app-debug.apk`。文件名带 androidTest 的 APK 仅供自动化测试使用。

调试版适合本地体验，构建间的签名可能不同。跨签名升级时，先在旧版「设置 → 导出备份」把 JSON 保存到应用外，核实文件可读后再卸载。安装新版后用「设置 → 恢复备份」，重新填写模型密钥。卸载会清除应用内的数据和升级前副本。

## 用钟楼夜班检查变量

1. 在「角色卡」点「导入 EC 示例卡」，确认导入后为闻笙新建存档。使用默认的本地演示即可。
2. 在「工作台 → 实体与变量」查看线索和信任。第一条开场中，闻笙拿到了断齿轮，信任从 40 升到 43。
3. 回到聊天，切到下一条开场。断齿轮消失，信任恢复为 40。点「变更记录 → 只看被拒绝的操作」可查看 AI 尝试修改锁定姓名的记录。切回第一条，断齿轮会重新出现。

[变量教程](docs/variables.md)介绍了纠错、临时锁、撤销、字段可见范围和自定义组件。示例卡在 [samples/ec-card.json](samples/ec-card.json)。

## 用雾港故事体验

1. 首次运行会导入林潮、阿禾、雾港地志和叙事预设。在「角色卡」选择林潮并新建存档，可以选择人设、附加世界书、预设和开场白。
2. 「设置」中聊天与推演默认各自使用本地演示。发送「铜钥匙在哪里？」。流式回复完成后，推演将钥匙写入已知世界。演示模型只用于检查流程。
3. 点击地图查看玩家已知信息。进入「工作台」查看时间线、完整世界、来源、幕后事件和上下文预览。幕后事实「失踪者在北岛修船」不应出现在聊天请求中。
4. 点击气泡可编辑、隐藏、加书签、多选或分支。本地演示中点击「重新生成」，林潮会收起钥匙，抽屉中的铜钥匙应随之消失。切回上一候选后等待重算，钥匙应重新出现。失败时可重试或手动跳过。预览不会消耗世界书持续时间。
5. 真实连接需填写 HTTPS 基础地址（如 https://api.openai.com/v1）、模型名及密钥。分别选择聊天和推演连接。推演服务会收到幕后信息。连接编辑时留空密钥将清除旧密钥。
6. 「设置 → 语义记忆检索」默认关闭。启用并选择兼容 Embeddings API 的 HTTPS 连接后，近期对话和角色可见记忆会用于相关度排序。服务接收近期可见对话，以及首次索引或内容改变的可见记忆。幕后事实不会上传。服务不可用时自动回退到本地全文检索。
7. 在「设置」用系统文件选择器导出明文 JSON。点「恢复备份」选择文件后，先核对资料、存档和消息数量。点「取消」可只做校验。点「确认替换」会覆盖本机数据，并清除模型密钥和脚本授权。恢复后需重新开启语义检索。操作前请先导出当前数据。勿把备份或使用中的卡片提交至公共仓库。

## 导入和扩展

- 在角色卡页导入 JSON、PNG 或 CHARX。先查看兼容性报告，再确认入库。资料旁的「原件」保留导入时的字节，「导出」使用当前编辑内容。
- 在「工作台 → 酒馆扩展与迁移」分别导入[正则](samples/regex.json)、[宏](samples/macro.json)、[快速回复](samples/quick.json)和[助手脚本](samples/tide.js)。打开存档设置选用，点「记下潮位」并确认，再在互动面板授权运行，点「查看潮位」检查输入框。命令不会替你向模型发送消息。
- 旧版数据库会在升级前备份，设置中可以导出升级前副本。卸载会同时清除本机副本。跨签名安装之前，务必先将旧版 JSON 备份保存到应用外。
- 第三方插件按接口逐项适配，请先阅读[支持范围和限制](docs/compatibility.md)。获准运行的面板可读取当前可见聊天和玩家可见的变量。写入要另行授权，仍须满足字段规则。

## 从干净环境构建

以 Linux x86_64 为例。需可访问 crates.io、Google Maven、Gradle 和 Android SDK 下载站。安装 Git、编译器、JDK 17、Python 3.11+、GJS、Rust stable、Gradle 8.11.1、Android SDK Command-line Tools。OpenJDK 21 也可用于 Gradle，CI 选用 Temurin 17。使用官方发行包，并核验发行方校验值。

```bash
sudo apt-get update
sudo apt-get install -y build-essential curl git unzip pkg-config python3 gjs libclang-dev openjdk-21-jdk
# 从 https://rustup.rs 安装 stable，并在新终端确认 cargo 和 rustup 可用
# 从 https://gradle.org/releases/ 解压 gradle-8.11.1-bin.zip 到 $HOME/opt
# 从 https://developer.android.com/studio 下载 command-line tools
# 解压至下方 latest 目录，保证 latest/bin/sdkmanager 存在
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
export PATH="$HOME/opt/gradle-8.11.1/bin:$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"
sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;27.2.12479018"
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi
rustup component add clippy
export CARGO_BUILD_JOBS=1
cargo install cargo-ndk --version 3.5.4 --locked
# 进入仓库根目录执行
python3 tests/offline.py
gjs tests/helper.js
# 可选桌面浏览器测试，需要 Firefox、python3-gi 和 gir1.2-gdkpixbuf-2.0
# python3 tests/panel.py
cargo test --locked --lib
cargo clippy --locked --lib --tests
bash scripts/native.sh
gradle --no-daemon :android:app:assembleDebug :android:app:assembleDebugAndroidTest :android:app:lintDebug
bash scripts/verify-apk.sh
adb devices
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
gradle --no-daemon :android:app:connectedDebugAndroidTest
```

真机需开启开发者选项和 USB 调试并确认本机授权。内存较小时建议关闭模拟器、使用真机，保留默认单工作线程。每次 Rust 接口变更后重跑 native.sh。仅生成 Kotlin 与 Swift 绑定可运行 `bash scripts/native.sh bindings`。仓库包含 Cargo.lock，构建脚本使用锁定依赖。

## 文档

- [实体、变量与纠错](docs/variables.md)
- [模块、数据与一致性](docs/architecture.md)
- [兼容清单和扩展权限](docs/compatibility.md)
- [向量接口接入](docs/vectors.md)
- [验收与发行检查](docs/release.md)
- [贡献指南](CONTRIBUTING.md) · [许可正文](LICENSE)
