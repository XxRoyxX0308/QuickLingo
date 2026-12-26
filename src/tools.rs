//! What QuickLingo works with: where it is downloaded from, and loading it.

use crate::Result;
use crate::kit::{Contents, Item, Kit};
use crate::model::Model;
use crate::ocr::{FINDER, Ocr, READERS};
use crate::translator::{PROGRAM, Translator};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Reads and translates.
pub struct Tools {
    pub ocr: Ocr,
    pub translator: Arc<Translator>,
}

impl Tools {
    pub fn load(folder: &Path, translator: Arc<Translator>) -> Result<Tools> {
        let ocr = Ocr::load(folder)?;
        Ok(Tools { ocr, translator })
    }
}

/// Usually "C:\Users\name\AppData\Local\QuickLingo".
pub fn default_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("QuickLingo"))
}

/// Everything that is needed to translate with this model.
pub fn kit(folder: PathBuf, model: Model) -> Kit {
    let mut items = ITEMS.to_vec();
    items.push(match model {
        Model::Best => BEST,
        Model::Light => LIGHT,
    });
    Kit { folder, items }
}

const BEST: Item = Item {
    url: "https://huggingface.co/tencent/Hy-MT3-7B-GGUF/resolve/\
          4447cb3fa166b0a9b7219fe942a7fa979ac46423/Hy-MT3-7B-Q4_K_M.gguf",
    file: Model::Best.file(),
    size: 5_145_531_232,
    sha256: "e08a5098918c6615e1a84fbe714637237bfdc832e17761bdde4bb65878eb17c9",
    contents: None,
};

const LIGHT: Item = Item {
    url: "https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/resolve/\
          02969629feae5b30a9c084179517a5de188f8862/Hy-MT3-1.8B-Q4_K_M.gguf",
    file: Model::Light.file(),
    size: 1_348_432_160,
    sha256: "bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942",
    contents: None,
};

/// What both models need.
const ITEMS: &[Item] = &[
    Item {
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/\
              28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
        file: FINDER,
        size: 9_880_512,
        sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
        contents: None,
    },
    Item {
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/\
              b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
        file: READERS[0].0,
        size: 21_159_378,
        sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
        contents: None,
    },
    Item {
        url: "https://huggingface.co/PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx/resolve/\
              5c6f574b8e2230adf4287b33e736d71b9fabd28e/inference.onnx",
        file: READERS[1].0,
        size: 13_418_787,
        sha256: "92f0b7785e64fc9090106a241cf4c1eb97472824558272751b88a2a4476d3a08",
        contents: None,
    },
    Item {
        url: "https://huggingface.co/PaddlePaddle/cyrillic_PP-OCRv5_mobile_rec_onnx/resolve/\
              2cef88145434beb8afa9dd82d77d799eb1ad7b29/inference.onnx",
        file: READERS[2].0,
        size: 8_048_799,
        sha256: "5371ee1ddaa7983cc62d0818d99e982b6804638c85e4f960d59a574094e172e5",
        contents: None,
    },
    Item {
        url: "https://download.visualstudio.microsoft.com/download/pr/\
              aad09a18-fd5d-45d3-91e5-9fc87e932d9f/\
              40d09d7e3ee369b84c7fb47cb76e773c54f2614e24d72fbcbf38a3821f67f86b/\
              Microsoft.VC.14.52.CRT.Redist.X64.base.vsix",
        file: "runtime.zip",
        size: 3_380_682,
        sha256: "40d09d7e3ee369b84c7fb47cb76e773c54f2614e24d72fbcbf38a3821f67f86b",
        contents: Some(Contents {
            is_wanted: |file| RUNTIME.contains(&file),
            last: RUNTIME[2],
        }),
    },
    Item {
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13708/\
              llama-b13708-bin-win-vulkan-x64.zip",
        file: "llama.zip",
        size: 31_191_924,
        sha256: "0a3da03bb171c3e587044b727765617c1822f0198318dd86b9f4476a761bb680",
        contents: Some(Contents {
            is_wanted: is_needed,
            last: PROGRAM,
        }),
    },
];

/// The Visual C++ runtime of Microsoft. The program needs it, and not every computer has it.
const RUNTIME: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// The archive has many programs. Only one of them is used, with its libraries.
fn is_needed(file: &str) -> bool {
    let is_shared = ["ggml", "libomp", "llama.dll", "llama-common", "mtmd"];
    let is_shared = is_shared.iter().any(|name| file.starts_with(name));
    let is_library = file.ends_with(".dll") && file != "ggml-rpc.dll";
    is_library && (is_shared || file.starts_with("llama-server")) || file == PROGRAM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_server_is_taken() {
        let needed = [
            PROGRAM,
            "llama-server-impl.dll",
            "ggml-vulkan.dll",
            "ggml-cpu-haswell.dll",
            "llama.dll",
        ];
        assert!(needed.into_iter().all(is_needed));
        let others = [
            "llama-cli.exe",
            "llama-cli-impl.dll",
            "ggml-rpc.dll",
            "LICENSE",
        ];
        assert!(!others.into_iter().any(is_needed));
    }
}
