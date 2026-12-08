import { afterAll, expect, test } from "bun:test";
import { join } from "node:path";
import { readDependencies } from "../src/dependencies";
import { cleanup, tempDir, writeTree } from "./helpers";

afterAll(cleanup);

const MANIFESTS: Record<string, string> = {
  "web/package.json": JSON.stringify({ dependencies: { react: "^19.0.0" }, devDependencies: { vitest: "^3.0.0" } }),
  "py/requirements-dev.txt": "# tools\nrequests[socks]>=2.31 ; python_version > '3.8'\n-r base.txt\nhttps://example.com/pkg.whl\nrich==13.7.0\n",
  "py/pyproject.toml": [
    "[project]",
    'dependencies = ["httpx>=0.27"]',
    "[project.optional-dependencies]",
    'docs = ["mkdocs"]',
    "[tool.poetry.dependencies]",
    'python = "^3.11"',
    'click = "^8.1"',
    "[tool.poetry.group.test.dependencies]",
    'pytest = { version = "^8.0" }',
  ].join("\n"),
  "go/go.mod": "module example.com/x\n\ngo 1.22\n\nrequire github.com/a/b v1.2.3\n\nrequire (\n\tgithub.com/c/d v0.4.0\n\tgolang.org/x/text v0.14.0 // indirect\n)\n",
  "rs/Cargo.toml": '[package]\nname = "x"\n\n[dependencies]\nserde = { version = "1.0", features = ["derive"] }\nlocal = { path = "../local" }\n\n[dev-dependencies]\ninsta = "1.34"\n',
  "java/pom.xml": "<project><dependencies><dependency><groupId>junit</groupId><artifactId>junit</artifactId><version>4.13.2</version><scope>test</scope></dependency><dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId></dependency></dependencies></project>",
  "android/app/build.gradle.kts": 'dependencies {\n    implementation("androidx.core:core-ktx:1.13.1")\n    testImplementation("junit:junit:4.13.2")\n    implementation(platform(libs.compose.bom))\n    ksp(libs.room.compiler)\n}\n',
  "android/gradle/libs.versions.toml": '[versions]\nroom = "2.6.1"\n\n[libraries]\nroom-compiler = { module = "androidx.room:room-compiler", version.ref = "room" }\ncompose-bom = { group = "androidx.compose", name = "compose-bom", version = "2024.06.00" }\n\n[plugins]\nandroid-app = { id = "com.android.application", version = "8.5.0" }\n',
  "rb/Gemfile": 'source "https://rubygems.org"\ngem "rails", "~> 7.1"\ngroup :development, :test do\n  gem "rspec"\nend\n',
  "php/composer.json": JSON.stringify({ require: { php: ">=8.1", "ext-json": "*", "laravel/framework": "^11.0" }, "require-dev": { phpunit: "^11" } }),
  "dart/pubspec.yaml": "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  http: ^1.2.0\ndev_dependencies:\n  lints: ^4.0.0\n",
  "cs/App.csproj": '<Project><ItemGroup><PackageReference Include="Newtonsoft.Json" Version="13.0.3" /><PackageReference Include="Serilog"><Version>3.1.1</Version></PackageReference></ItemGroup></Project>',
  "broken/package.json": "{ not json",
  "Dockerfile": "FROM alpine\n",
  ".github/workflows/ci.yml": "on: push\n",
  "platform/Android.bp": "cc_library {}\n",
};

test("reads every supported manifest and records parse errors", async () => {
  const root = tempDir();
  writeTree(root, MANIFESTS);
  const files = Object.keys(MANIFESTS).map((rel) => ({ rel, abs: join(root, rel) }));
  const r = await readDependencies(files);
  const of = (manifest: string) => r.dependencies.filter((d) => d.manifest === manifest).map((d) => [d.name, d.version, d.scope]);

  expect(of("web/package.json")).toEqual([["react", "^19.0.0", "prod"], ["vitest", "^3.0.0", "dev"]]);
  expect(of("py/requirements-dev.txt")).toEqual([["requests", ">=2.31", "prod"], ["rich", "==13.7.0", "prod"]]);
  expect(of("py/pyproject.toml")).toEqual([["httpx", ">=0.27", "prod"], ["mkdocs", "", "docs"], ["click", "^8.1", "prod"], ["pytest", "^8.0", "test"]]);
  expect(of("go/go.mod")).toEqual([["github.com/a/b", "v1.2.3", "prod"], ["github.com/c/d", "v0.4.0", "prod"], ["golang.org/x/text", "v0.14.0", "indirect"]]);
  expect(of("rs/Cargo.toml")).toEqual([["serde", "1.0", "prod"], ["local", "path", "prod"], ["insta", "1.34", "dev"]]);
  expect(of("java/pom.xml")).toEqual([["junit:junit", "4.13.2", "test"], ["com.google.guava:guava", "", "compile"]]);
  expect(of("android/app/build.gradle.kts")).toEqual([
    ["androidx.core:core-ktx", "1.13.1", "implementation"],
    ["junit:junit", "4.13.2", "testImplementation"],
    ["libs.compose.bom", "catalog", "implementation"],
    ["libs.room.compiler", "catalog", "ksp"],
  ]);
  expect(of("android/gradle/libs.versions.toml")).toEqual([
    ["androidx.room:room-compiler", "2.6.1", "library"],
    ["androidx.compose:compose-bom", "2024.06.00", "library"],
    ["com.android.application", "8.5.0", "plugin"],
  ]);
  expect(of("rb/Gemfile")).toEqual([["rails", "~> 7.1", "prod"], ["rspec", "", "development,test"]]);
  expect(of("php/composer.json")).toEqual([["laravel/framework", "^11.0", "prod"], ["phpunit", "^11", "dev"]]);
  expect(of("dart/pubspec.yaml")).toEqual([["flutter", "sdk", "prod"], ["http", "^1.2.0", "prod"], ["lints", "^4.0.0", "dev"]]);
  expect(of("cs/App.csproj")).toEqual([["Newtonsoft.Json", "13.0.3", "prod"], ["Serilog", "3.1.1", "prod"]]);

  const broken = r.manifests.find((m) => m.path === "broken/package.json");
  expect(broken?.count).toBe(0);
  expect(broken?.error).toBeTruthy();
});

test("detects build, package and CI tools", async () => {
  const root = tempDir();
  writeTree(root, MANIFESTS);
  const files = Object.keys(MANIFESTS).map((rel) => ({ rel, abs: join(root, rel) }));
  const tools = (await readDependencies(files)).tooling.map((t) => t.name);
  for (const name of ["Gradle", "Maven", "Node.js package", "Python packaging", "Go modules", "Cargo", "Bundler", "Composer", "Flutter / Dart pub", ".NET", "Docker", "GitHub Actions", "Soong (Android.bp)"]) {
    expect(tools).toContain(name);
  }
});
