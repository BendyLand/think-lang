// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "think",
    products: [
        .library(name: "ThinkCore", targets: ["ThinkCore"]),
        .executable(name: "think", targets: ["ThinkCLI"]),
    ],
    targets: [
        .target(
            name: "ThinkCore"
        ),
        .executableTarget(
            name: "ThinkCLI",
            dependencies: ["ThinkCore"]
        ),
        .testTarget(
            name: "ThinkTests",
            dependencies: ["ThinkCore"]
        ),
    ]
)
