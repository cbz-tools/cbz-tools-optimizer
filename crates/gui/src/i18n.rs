use std::sync::atomic::{AtomicU8, Ordering};
static LANGUAGE: AtomicU8 = AtomicU8::new(0);
pub fn set_language(value: &str) {
    LANGUAGE.store(
        match value {
            "ja" => 1,
            "zh" => 2,
            _ => 0,
        },
        Ordering::Relaxed,
    );
}
pub fn tr(text: &str) -> String {
    let translated = match (LANGUAGE.load(Ordering::Relaxed), text) {
        (1, "Settings") => "設定",
        (2, "Settings") => "设置",
        (1, "Save") => "保存",
        (2, "Save") => "保存",
        (1, "Cancel") => "キャンセル",
        (2, "Cancel") => "取消",
        (1, "Close") => "閉じる",
        (2, "Close") => "关闭",
        (1, "Delete") => "削除",
        (2, "Delete") => "删除",
        (1, "Rename") => "名前変更",
        (2, "Rename") => "重命名",
        (1, "Duplicate") => "複製",
        (2, "Duplicate") => "复制",
        (1, "About") => "このアプリについて",
        (2, "About") => "关于",
        (1, "Help") => "操作説明",
        (2, "Help") => "帮助",
        (1, "Run") => "実行",
        (2, "Run") => "运行",
        (1, "Stop") => "停止",
        (2, "Stop") => "停止",
        (1, "Stopping...") => "停止処理中...",
        (2, "Stopping...") => "正在停止...",
        (1, "Add files") => "ファイル追加",
        (2, "Add files") => "添加文件",
        (1, "Add folder") => "フォルダー追加",
        (2, "Add folder") => "添加文件夹",
        (1, "Add Files") => "ファイル追加",
        (2, "Add Files") => "添加文件",
        (1, "Add Folder") => "フォルダー追加",
        (2, "Add Folder") => "添加文件夹",
        (1, "Remove") => "除外",
        (2, "Remove") => "移除",
        (1, "Clear") => "クリア",
        (2, "Clear") => "清空",
        (1, "Browse") => "参照",
        (2, "Browse") => "浏览",
        (1, "Profile name") => "プロファイル名",
        (2, "Profile name") => "配置名称",
        (1, "Image size preset") => "画像サイズプリセット",
        (2, "Image size preset") => "图像尺寸预设",
        (1, "Maximum width (px)") => "最大幅 (px)",
        (2, "Maximum width (px)") => "最大宽度 (px)",
        (1, "Maximum height (px)") => "最大高さ (px)",
        (2, "Maximum height (px)") => "最大高度 (px)",
        (1, "Output format") => "出力形式",
        (2, "Output format") => "输出格式",
        (1, "Quality (1–100)") => "品質 (1–100)",
        (2, "Quality (1–100)") => "质量 (1–100)",
        (1, "Mode") => "処理モード",
        (2, "Mode") => "处理模式",
        (1, "Resize + Convert") => "リサイズ＋変換",
        (2, "Resize + Convert") => "缩放＋转换",
        (1, "Bounded") => "間隔を制限",
        (2, "Bounded") => "限制间隔",
        (1, "Use encoded output") => "変換結果を使用",
        (2, "Use encoded output") => "使用编码结果",
        (1, "Keep original if output is larger") => "大きくなる場合は元画像を保持",
        (2, "Keep original if output is larger") => "输出较大时保留原图",
        (1, "Skip") => "スキップ",
        (2, "Skip") => "跳过",
        (1, "Overwrite") => "上書き",
        (2, "Overwrite") => "覆盖",
        (1, "Console") => "コンソール",
        (2, "Console") => "控制台",
        (1, "Silent") => "出力なし",
        (2, "Silent") => "静默",
        (1, "Console + File") => "コンソール＋ファイル",
        (2, "Console + File") => "控制台＋文件",
        (1, "Convert Only") => "変換のみ",
        (2, "Convert Only") => "仅转换",
        (1, "Resize filter") => "リサイズフィルター",
        (2, "Resize filter") => "缩放滤镜",
        (1, "Animated WebP resize filter") => "Animated WebP リサイズフィルター",
        (2, "Animated WebP resize filter") => "动画 WebP 缩放滤镜",
        (1, "Animated WebP keyframes") => "Animated WebP キーフレーム",
        (2, "Animated WebP keyframes") => "动画 WebP 关键帧",
        (1, "Keyframe minimum") => "キーフレーム最小間隔",
        (2, "Keyframe minimum") => "关键帧最小间隔",
        (1, "Keyframe maximum") => "キーフレーム最大間隔",
        (2, "Keyframe maximum") => "关键帧最大间隔",
        (1, "Animated WebP output policy") => "Animated WebP 出力ポリシー",
        (2, "Animated WebP output policy") => "动画 WebP 输出策略",
        (1, "Output directory (empty = input)") => "出力先 (空欄 = 入力元)",
        (2, "Output directory (empty = input)") => "输出目录 (空 = 输入目录)",
        (1, "Output suffix") => "出力サフィックス",
        (2, "Output suffix") => "输出后缀",
        (1, "Existing output") => "既存ファイル処理",
        (2, "Existing output") => "现有文件处理",
        (1, "Threads (0 = automatic)") => "スレッド数 (0 = 自動)",
        (2, "Threads (0 = automatic)") => "线程数 (0 = 自动)",
        (1, "Log mode") => "ログモード",
        (2, "Log mode") => "日志模式",
        (1, "Reset to defaults") => "初期値に戻す",
        (2, "Reset to defaults") => "恢复默认值",
        (1, "Keep job log history (20 jobs)") => "ログ履歴を保持 (20ジョブ)",
        (2, "Keep job log history (20 jobs)") => "保留日志历史 (20个任务)",
        (1, "General") => "一般",
        (2, "General") => "常规",
        (1, "Animated WebP") => "アニメーション WebP",
        (2, "Animated WebP") => "动画 WebP",
        (1, "Pending") => "待機",
        (2, "Pending") => "等待",
        (1, "Running") => "実行中",
        (2, "Running") => "运行中",
        (1, "Completed") => "完了",
        (2, "Completed") => "完成",
        (
            1,
            "Original images retained because static WebP encoding cannot exceed 16383 pixels on either axis: {count}",
        ) => "静的 WebP エンコードは各軸 16383 ピクセルまでのため、元画像を保持した数: {count}",
        (
            2,
            "Original images retained because static WebP encoding cannot exceed 16383 pixels on either axis: {count}",
        ) => "静态 WebP 编码的任一轴不能超过 16383 像素，因此保留的原图数量：{count}",
        (1, "Skipped") => "スキップ",
        (2, "Skipped") => "已跳过",
        (1, "Error") => "エラー",
        (2, "Error") => "错误",
        (1, "Cancelled") => "中断",
        (2, "Cancelled") => "已取消",
        (1, "File") => "ファイル",
        (2, "File") => "文件",
        (1, "Status") => "状態",
        (2, "Status") => "状态",
        (1, "Size / Time") => "容量 / 時間",
        (2, "Size / Time") => "大小 / 用时",
        (1, "Job Log") => "一括ログ",
        (2, "Job Log") => "任务日志",
        (1, "File Log") => "ファイルログ",
        (2, "File Log") => "文件日志",
        (1, "Export") => "書き出し",
        (2, "Export") => "导出",
        (1, "Copy") => "コピー",
        (2, "Copy") => "复制",
        (1, "On") => "オン",
        (2, "On") => "开",
        (1, "Off") => "オフ",
        (2, "Off") => "关",
        (1, "Selected") => "選択分",
        (2, "Selected") => "所选",
        (1, "All") => "全件",
        (2, "All") => "全部",
        (1, "Maximum size: {width} × {height} px") => "上限：{width} × {height} px",
        (2, "Maximum size: {width} × {height} px") => "最大尺寸：{width} × {height} px",
        (1, "Use the maximum width and height entered below.") => {
            "下の「最大幅」「最大高さ」を使います。"
        }
        (2, "Use the maximum width and height entered below.") => "使用下方输入的最大宽度和高度。",
        (1, "Size settings are not used in Convert Only mode.") => {
            "変換のみモードではサイズ設定を使いません。"
        }
        (2, "Size settings are not used in Convert Only mode.") => "仅转换模式不会使用尺寸设置。",
        (1, "Convert images to JPEG using the quality setting.") => {
            "画質設定に従ってJPEGに変換します。"
        }
        (2, "Convert images to JPEG using the quality setting.") => "按质量设置转换为 JPEG。",
        (1, "Convert images to lossless PNG.") => "可逆圧縮のPNGに変換します。",
        (2, "Convert images to lossless PNG.") => "转换为无损 PNG。",
        (1, "Convert images to WebP.") => "WebPに変換します。",
        (2, "Convert images to WebP.") => "转换为 WebP。",
        (1, "Convert images to AVIF.") => "AVIFに変換します。",
        (2, "Convert images to AVIF.") => "转换为 AVIF。",
        (1, "Convert static images to lossless JPEG XL. Convert Only is required.") => {
            "静止画を可逆圧縮のJPEG XLに変換します。「変換のみ」が必要です。"
        }
        (2, "Convert static images to lossless JPEG XL. Convert Only is required.") => {
            "将静态图像转换为无损 JPEG XL。需要仅转换模式。"
        }
        (1, "Keep the source image format when supported.") => {
            "対応する場合は元の画像形式を維持します。"
        }
        (2, "Keep the source image format when supported.") => "在支持的情况下保留原图像格式。",
        (1, "Apply the size limit and convert to the selected format.") => {
            "上限サイズに合わせて縮小し、選択した形式に変換します。"
        }
        (2, "Apply the size limit and convert to the selected format.") => {
            "按尺寸上限缩放并转换为选定格式。"
        }
        (1, "Convert to the selected format without resizing.") => {
            "サイズを変えずに、選択した形式に変換します。"
        }
        (2, "Convert to the selected format without resizing.") => "不调整尺寸，只转换为选定格式。",
        (1, "Choose another output format to enable resizing.") => {
            "リサイズするには、先に出力形式をJPEG XL以外に変更してください。"
        }
        (2, "Choose another output format to enable resizing.") => {
            "若要调整尺寸，请先选择 JPEG XL 以外的输出格式。"
        }
        (1, "Fast resizing with a softer result.") => {
            "高速に縮小します。仕上がりはやや柔らかめです。"
        }
        (2, "Fast resizing with a softer result.") => "快速缩放，结果较柔和。",
        (1, "A balanced filter with sharper edges than Bilinear.") => {
            "速度とシャープさのバランスを取ります。"
        }
        (2, "A balanced filter with sharper edges than Bilinear.") => {
            "在速度与清晰度之间取得平衡。"
        }
        (1, "Preserve fine detail when resizing; can take longer.") => {
            "細かい部分を保って縮小します。処理時間が長くなることがあります。"
        }
        (2, "Preserve fine detail when resizing; can take longer.") => {
            "缩放时保留细节，但可能耗时更长。"
        }
        (1, "Control the minimum and maximum keyframe interval.") => {
            "キーフレームの最小・最大間隔を指定します。"
        }
        (2, "Control the minimum and maximum keyframe interval.") => "设置关键帧的最小和最大间隔。",
        (1, "Do not enforce a keyframe interval.") => "キーフレームの間隔を指定しません。",
        (2, "Do not enforce a keyframe interval.") => "不限制关键帧间隔。",
        (1, "Use the encoded WebP even if it is larger.") => "変換後のWebPが大きくても使用します。",
        (2, "Use the encoded WebP even if it is larger.") => "即使编码后的 WebP 更大，也使用它。",
        (1, "Keep the original if the encoded WebP is larger.") => {
            "変換後のWebPが大きければ元画像を残します。"
        }
        (2, "Keep the original if the encoded WebP is larger.") => {
            "如果编码后的 WebP 更大，则保留原图。"
        }
        (1, "Skip conversion when the output file already exists.") => {
            "同じ名前の出力ファイルがあれば、変換をスキップします。"
        }
        (2, "Skip conversion when the output file already exists.") => {
            "如果输出文件已存在，则跳过转换。"
        }
        (1, "Save under a new name; keep the existing output.") => {
            "別名で保存し、既存の出力ファイルは残します。"
        }
        (2, "Save under a new name; keep the existing output.") => "另存为新文件名，保留现有输出。",
        (1, "Replace the existing output file if conversion succeeds.") => {
            "変換に成功したら既存の出力ファイルを置き換えます。"
        }
        (2, "Replace the existing output file if conversion succeeds.") => {
            "转换成功后替换现有输出文件。"
        }
        (1, "Do not output a log to the console or a file.") => {
            "コンソールにもファイルにもログを出力しません。"
        }
        (2, "Do not output a log to the console or a file.") => "不向控制台或文件输出日志。",
        (1, "Output the log to the console only.") => "コンソールにだけログを出力します。",
        (2, "Output the log to the console only.") => "仅向控制台输出日志。",
        (1, "Write the log to a file only.") => "ファイルにだけログを出力します。",
        (2, "Write the log to a file only.") => "仅将日志写入文件。",
        (1, "Output the log to both the console and a file.") => {
            "コンソールとファイルの両方にログを出力します。"
        }
        (2, "Output the log to both the console and a file.") => "同时向控制台和文件输出日志。",
        (1, "Keep the latest 20 job logs in history.") => "直近20件のジョブログを履歴に残します。",
        (2, "Keep the latest 20 job logs in history.") => "保留最近 20 次任务的日志。",
        (1, "Do not keep new job logs in history.") => "新しいジョブログを履歴に残しません。",
        (2, "Do not keep new job logs in history.") => "不在历史记录中保存新的任务日志。",
        (1, "JPEG XL output requires Convert Only.") => "JPEG XLへの出力は「変換のみ」で使えます。",
        (2, "JPEG XL output requires Convert Only.") => "JPEG XL 输出需要仅转换模式。",
        _ => text,
    };
    translated.to_owned()
}
