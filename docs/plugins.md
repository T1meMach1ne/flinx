# Flinx 本地插件开发指南

Flinx 自动扫描数据目录下的 `plugins` 文件夹。每个插件放在独立子目录中，通过 `manifest.json` 声明元数据、触发词和执行脚本。本地插件不写入数据库，也不会包含在 WebDAV 同步包中。

## 快速开始

1. 打开 Flinx 设置页，在「本地插件目录」区域点击「生成示例插件」。
2. 点击「打开插件目录」，可以看到新生成的 `hello-flinx` 文件夹。
3. 回到启动器，输入 `hello` 或 `hello world` 回车即可运行。

## 目录结构

```text
<data_dir>/plugins/
└── hello-flinx/
    ├── manifest.json
    └── run.ps1          # Windows 示例脚本（macOS 下为 run.sh）
```

以 `.` 开头的隐藏目录（如 `.git`）会被忽略。其他一级子目录如果没有合法的 `manifest.json`，会在设置页展示对应的错误诊断信息。

## `manifest.json` 字段说明

| 字段 | 必填 | 类型 | 说明 |
| :--- | :--- | :--- | :--- |
| `id` | 是 | `string` | 插件唯一标识，不能与其他插件重复 |
| `title` | 是 | `string` | 启动器与设置页显示的插件名称 |
| `keyword` | 是 | `string` | 启动器触发词（支持带参输入，如 `hello world`） |
| `description` | 否 | `string` | 插件简介 |
| `shell` | 否 | `string` | 执行环境。Windows 默认 `powershell`（可选 `cmd`、`python`），macOS 默认 `sh`（可选 `python3`） |
| `entry` | 二选一 | `string` | 相对插件目录的脚本文件路径，如 `run.ps1`。禁止越出插件目录（如 `../`） |
| `script` | 二选一 | `string` | 内联脚本内容。当未提供 `entry` 时生效 |
| `mode` | 否 | `string` | 输出模式。默认 `script_filter`（渲染交互式列表），也可设为 `text`（展示原始 stdout/stderr） |
| `working_dir` | 否 | `string` | 工作目录。支持绝对路径或相对插件目录的路径，默认是插件目录本身 |
| `live_query` | 否 | `boolean` | 是否在 Script Filter 面板内输入时防抖（220ms）重跑脚本。省略时根据脚本是否包含 `{{query}}` / `{{arg}}` 自动推断 |

## 模板变量

脚本正文支持以下参数占位符，执行前由 Flinx 替换为用户输入的参数：

- `{{query}}` 或 `{{arg}}` / `{{args}}`：完整参数字符串
- `{{1}}`、`{{2}}` ...：按空白拆分后的第 N 个位置参数

## Script Filter 输出协议

当 `mode` 为 `script_filter` 时，脚本需向标准输出（stdout）打印合法 JSON，支持对象包装或直接数组两种格式：

```json
{
  "items": [
    {
      "id": "item-1",
      "title": "主标题",
      "subtitle": "副标题说明",
      "arg": "主动作参数",
      "action": "copy",
      "badge": "标签",
      "secondary_action": "paste",
      "secondary_arg": "次动作参数（可选，省略时复用 arg）",
      "secondary_label": "粘贴"
    }
  ]
}
```

### 支持的动作（`action` 与 `secondary_action`）

- `copy`：复制 `arg` 到剪贴板（默认值）
- `paste`：直接将 `arg` 粘贴到上一个前台应用
- `open_url`：用默认浏览器打开链接
- `open_path`：打开本地文件或目录

在结果面板中按 `Enter` 执行 `action`，按 `Shift+Enter` 执行 `secondary_action`。

## 常见加载错误排查

在设置页「本地插件目录」点击「刷新插件」即可查看每个失败目录的错误类型：

- `missing_manifest`：子目录中缺少 `manifest.json`
- `invalid_json`：`manifest.json` 语法错误（具体行号和列号会直接显示）
- `missing_required_fields`：`id`、`title` 或 `keyword` 为空
- `duplicate_id`：多个插件使用了相同的 `id`
- `path_traversal`：`entry` 指向了插件目录之外的路径，已被安全策略拒绝
- `invalid_entry_path`：`entry` 指定的文件不存在或不可读
- `empty_script`：入口脚本内容为空，或既未配置 `entry` 也未配置 `script`
