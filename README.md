# NativeTavern

以 Android 9+ 为首发平台的原生 AI 角色扮演客户端。Rust 负责存档、提示词、模型请求和世界状态，Kotlin 与 Jetpack Compose 提供简体中文界面。本地优先，无需注册、Node.js 或本地服务器。许可证为 GPL-3.0-or-later。

**0.3.0 开发预览**。新增带版本的实体组件规则、按候选生效的变量记录和纠错工具。新安装保持空白，不带默认角色、聊天记录或演示资料。真实模型、实体设备和第三方扩展仍需分别验证。

## 安装调试版

在 [GitHub Actions](https://github.com/2892541261h-ctrl/NativeTavern/actions/workflows/build.yml) 中打开 main 分支最近一次通过的构建，登录后在 Artifacts 下载 NativeTavern-debug。归档只包含应用 APK，不包含 instrumentation 测试 APK。解压后安装 `android/app/build/outputs/apk/debug/app-debug.apk`。

调试版适合本地体验，构建间的签名可能不同。跨签名升级时，先在旧版「设置 → 导出备份」把 JSON 保存到应用外，核实文件可读后再卸载。安装新版后用「设置 → 恢复备份」，重新填写模型密钥。卸载会清除应用内的数据和升级前副本。

## 首次启动

全新安装后，角色卡、存档、世界书、预设、人设和连接均为空。应用不会自动导入开发样例或创建测试聊天。使用「角色卡 → 导入」添加自己的 JSON、PNG 或 CHARX，也可以创建空白角色。要发送模型请求，再在「设置」中配置服务。

[变量教程](docs/variables.md)介绍纠错、临时锁、撤销、字段可见范围和自定义组件。仓库的 `samples/` 目录只供开发和源码级检查使用，其中的角色卡、聊天扩展和预设不会打进 APK。

「设置 → 语义记忆检索」默认关闭。启用并选择兼容 Embeddings API 的 HTTPS 连接后，近期可见对话和角色可见记忆会用于相关度排序。幕后事实不会上传。服务不可用时自动回退到本地全文检索。

在「设置」用系统文件选择器导出明文 JSON。点「恢复备份」选择文件后，先核对资料、存档和消息数量。点「取消」可只做校验。点「确认替换」会覆盖本机数据，并清除模型密钥和脚本授权。恢复后需重新开启语义检索。操作前请先导出当前数据。勿把备份或使用中的卡片提交至公共仓库。

## 导入和扩展

- 在角色卡页导入 JSON、PNG 或 CHARX。先查看兼容性报告，再确认入库。资料旁的「原件」保留导入时的字节，「导出」使用当前编辑内容。
- 仓库的 `samples/` 目录包含开发用正则、宏、快速回复和助手脚本示例。它们不会随 APK 安装。导入自己的扩展前，请先阅读[支持范围和限制](docs/compatibility.md)。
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
