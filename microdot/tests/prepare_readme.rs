use askama::Template;
use libmicrodot::util::{compile_input_string_content, git_root, write_if_different};
use std::fs;
use std::path::PathBuf;

#[derive(Template)]
#[template(path = "README.md")]
struct ReadMe {
    fellowship_content: String,
    business_content: String,
}

#[test]
fn prepare_readme() {
    // generates the readme for the repo, ensuring that everything works correctly.

    let examples = git_root().unwrap().join("examples");
    let mut scripts: Vec<_> = fs::read_dir(&examples)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "txt")
                && !path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with(".nodes.txt")
        })
        .collect();
    scripts.sort();
    assert!(!scripts.is_empty(), "no example scripts found");

    for script in scripts {
        compile_input_string_content(script.clone());
        let svg = fs::read_to_string(script.with_extension("svg")).unwrap();
        resvg::usvg::Tree::from_str(&svg, &Default::default()).unwrap();
        for extension in ["json", "nodes.txt", "log"] {
            assert!(script.with_extension(extension).is_file());
        }
    }

    let fellowship_content = examples.join("fellowship.log");
    let business_content = examples.join("business_example_1.log");

    fn content(path: PathBuf) -> String {
        fs::read_to_string(path).expect("couldn't load log file")
    }

    let readme = ReadMe {
        fellowship_content: content(fellowship_content),
        business_content: content(business_content),
    };

    let git_root = git_root().unwrap();

    let readme_path = git_root.join("README.md");
    let readme_content = readme.render().unwrap();
    write_if_different(readme_path, readme_content).unwrap();
}
