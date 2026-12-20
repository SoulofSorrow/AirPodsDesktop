// Turns the chroma-matte AVI renders of the Qt version into WebM videos with an alpha channel.
//
// Reads raw RGBA frames on stdin and writes them back with the matte removed, using the keying
// of the Qt version (Source/Gui/Widget/AnimationView.cpp) unchanged. See README.md.
//
// SPDX-License-Identifier: GPL-3.0-or-later

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <string>
#include <vector>

#include <QImage>

namespace Detail {

// White devices are only a few RGB levels away from the compressed matte. Allow only codec
// rounding here; a broad chroma tolerance removes the case and stems with the background.
constexpr int kMatteDistance = 2;
constexpr int kChromaMatteDistance = 12;
constexpr int kChromaRange = 128;
constexpr int kChromaSpill = 16;
constexpr int kForegroundDistance = 24;
constexpr int kDarkForegroundDistance = 96;
constexpr int kDarkForegroundLuma = 96;
constexpr int kSoftEdgeDistance = 224;
constexpr int kForegroundSearchRadius = 4;
constexpr int kDarkForegroundSearchRadius = 8;
constexpr int kEdgeSearchRadius = 2;
constexpr int kDarkEdgeSearchRadius = 4;
constexpr int kMinimumForegroundAreaDivisor = 600;
constexpr int kForegroundIslandAlpha = 32;

int ColorDistance(QRgb pixel, QRgb matte)
{
    return (std::max)(
        {std::abs(qRed(pixel) - qRed(matte)), std::abs(qGreen(pixel) - qGreen(matte)),
         std::abs(qBlue(pixel) - qBlue(matte))});
}

int MatteDistance(QRgb pixel, const std::vector<QRgb> &palette)
{
    int distance = 255;
    for (const auto matte : palette) {
        distance = (std::min)(distance, ColorDistance(pixel, matte));
    }
    return distance;
}

QRgb NearestMatte(QRgb pixel, const std::vector<QRgb> &palette)
{
    return *std::min_element(palette.cbegin(), palette.cend(), [pixel](QRgb lhs, QRgb rhs) {
        return ColorDistance(pixel, lhs) < ColorDistance(pixel, rhs);
    });
}

bool IsMatte(QRgb pixel, const std::vector<QRgb> &palette, int tolerance)
{
    return qAlpha(pixel) != 0 && MatteDistance(pixel, palette) <= tolerance;
}

// Spill pulls a pixel toward the chroma matte: the matte's strong channels rise above its weak
// ones. Renders of pink or purple products use a green matte instead of magenta, so the test
// follows whichever matte the frame carries rather than assuming one.
bool IsChromaSpill(QRgb pixel, QRgb matte)
{
    const int channels[]{qRed(pixel), qGreen(pixel), qBlue(pixel)};
    const int matteChannels[]{qRed(matte), qGreen(matte), qBlue(matte)};
    int strongMinimum = 255, weakMaximum = 0;
    for (int i = 0; i < 3; ++i) {
        if (matteChannels[i] >= 128) {
            strongMinimum = (std::min)(strongMinimum, channels[i]);
        }
        else {
            weakMaximum = (std::max)(weakMaximum, channels[i]);
        }
    }
    return strongMinimum - weakMaximum >= kChromaSpill;
}

//
// Clears matte-coloured pixels connected to the frame corners. Some animations crop white device
// artwork against the right edge, so seeding every border pixel would erase that foreground too.
// Starting from guaranteed-background corners lets the device outline stop the flood fill.
//
void KnockOutAnimationBackground(QImage &image)
{
    const int width = image.width(), height = image.height();
    if (width == 0 || height == 0) {
        return;
    }

    const auto stride = image.bytesPerLine() / static_cast<int>(sizeof(QRgb));
    auto *pixels = reinterpret_cast<QRgb *>(image.bits());
    const auto at = [&](int x, int y) -> QRgb & { return pixels[y * stride + x]; };

    std::vector<QRgb> mattePalette;
    mattePalette.reserve(4);
    const auto addMatte = [&](QRgb sample) {
        const auto alreadyRepresented =
            std::any_of(mattePalette.cbegin(), mattePalette.cend(), [sample](QRgb matte) {
                return ColorDistance(sample, matte) <= kMatteDistance;
            });
        if (!alreadyRepresented) {
            mattePalette.push_back(sample);
        }
    };

    // Only corners are guaranteed background. Following smooth colour changes along an edge can
    // walk into a cropped white case and add its colours to the background palette.
    addMatte(at(0, 0));
    addMatte(at(width - 1, 0));
    addMatte(at(0, height - 1));
    addMatte(at(width - 1, height - 1));

    const auto chromaMatteIt =
        std::find_if(mattePalette.cbegin(), mattePalette.cend(), [](QRgb matte) {
            const auto [minimum, maximum] = std::minmax({qRed(matte), qGreen(matte), qBlue(matte)});
            return maximum - minimum >= kChromaRange;
        });
    const bool chromaMatte = chromaMatteIt != mattePalette.cend();
    const QRgb chromaMatteColor = chromaMatte ? *chromaMatteIt : QRgb{};
    const int matteTolerance = chromaMatte ? kChromaMatteDistance : kMatteDistance;

    std::vector<std::pair<int, int>> stack;
    stack.reserve(4096);

    const auto seed = [&](int x, int y) {
        if (IsMatte(at(x, y), mattePalette, matteTolerance)) {
            stack.emplace_back(x, y);
        }
    };
    seed(0, 0);
    seed(width - 1, 0);
    seed(0, height - 1);
    seed(width - 1, height - 1);

    // Scanline flood fill. A cleared pixel has alpha 0 and therefore never matches again.
    while (!stack.empty()) {
        auto [x, y] = stack.back();
        stack.pop_back();

        if (!IsMatte(at(x, y), mattePalette, matteTolerance)) {
            continue;
        }

        int left = x;
        while (left > 0 && IsMatte(at(left - 1, y), mattePalette, matteTolerance)) {
            --left;
        }
        int right = x;
        while (right < width - 1 && IsMatte(at(right + 1, y), mattePalette, matteTolerance)) {
            ++right;
        }

        for (int i = left; i <= right; ++i) {
            at(i, y) = 0;
        }

        for (const int ny : {y - 1, y + 1}) {
            if (ny < 0 || ny >= height) {
                continue;
            }
            bool inSpan = false;
            for (int i = left; i <= right; ++i) {
                const bool isMatte = IsMatte(at(i, ny), mattePalette, matteTolerance);
                if (isMatte && !inSpan) {
                    stack.emplace_back(i, ny);
                }
                inSpan = isMatte;
            }
        }
    }

    if (chromaMatte) {
        // The generated chroma matte cannot occur naturally in the product, so enclosed samples
        // are always background and can be removed without the white-on-white preservation logic.
        for (int y = 0; y < height; ++y) {
            for (int x = 0; x < width; ++x) {
                if (IsMatte(at(x, y), mattePalette, matteTolerance)) {
                    at(x, y) = 0;
                }
            }
        }
    }

    // Reconstruct antialiased edge pixels against transparency. Looking up a nearby foreground
    // colour also removes the white spill that otherwise becomes a bright outline in dark mode.
    std::vector<bool> clear(static_cast<size_t>(width) * height);
    const auto index = [width](int x, int y) { return static_cast<size_t>(y) * width + x; };
    qint64 foregroundLuma = 0;
    int foregroundPixelCount = 0;
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            clear[index(x, y)] = qAlpha(at(x, y)) == 0;
            if (!clear[index(x, y)]) {
                foregroundLuma += qGray(at(x, y));
                ++foregroundPixelCount;
            }
        }
    }
    const bool darkForeground =
        foregroundPixelCount > 0 && foregroundLuma / foregroundPixelCount < kDarkForegroundLuma;
    const int foregroundSearchRadius =
        darkForeground || chromaMatte ? kDarkForegroundSearchRadius : kForegroundSearchRadius;
    const int edgeSearchRadius =
        darkForeground || chromaMatte ? kDarkEdgeSearchRadius : kEdgeSearchRadius;
    const int minimumForegroundDistance =
        darkForeground ? kDarkForegroundDistance : kForegroundDistance;
    const QImage edgeSource = image.copy();
    const auto edgeStride = edgeSource.bytesPerLine() / static_cast<int>(sizeof(QRgb));
    const auto *edgePixels = reinterpret_cast<const QRgb *>(edgeSource.constBits());
    const auto edgeAt = [&](int x, int y) { return edgePixels[y * edgeStride + x]; };
    const auto isClear = [&](int x, int y) {
        return x >= 0 && y >= 0 && x < width && y < height && clear[index(x, y)];
    };
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            const auto pixel = edgeAt(x, y);
            if (qAlpha(pixel) == 0) {
                continue;
            }
            const auto distance = MatteDistance(pixel, mattePalette);
            const bool chromaContaminated = chromaMatte && IsChromaSpill(pixel, chromaMatteColor);
            if (chromaMatte && !chromaContaminated) {
                continue;
            }
            bool nearClear = chromaContaminated;
            for (int dy = -edgeSearchRadius; dy <= edgeSearchRadius && !nearClear; ++dy) {
                for (int dx = -edgeSearchRadius; dx <= edgeSearchRadius; ++dx) {
                    if ((dx != 0 || dy != 0) && isClear(x + dx, y + dy)) {
                        nearClear = true;
                        break;
                    }
                }
            }
            if (!nearClear) {
                continue;
            }
            if (!chromaMatte && distance >= kSoftEdgeDistance) {
                continue;
            }

            QRgb foreground = pixel;
            int foregroundDistance = distance;
            for (int sy = (std::max)(0, y - foregroundSearchRadius);
                 sy <= (std::min)(height - 1, y + foregroundSearchRadius); ++sy)
            {
                for (int sx = (std::max)(0, x - foregroundSearchRadius);
                     sx <= (std::min)(width - 1, x + foregroundSearchRadius); ++sx)
                {
                    if (clear[index(sx, sy)]) {
                        continue;
                    }
                    const int candidateDistance = MatteDistance(edgeAt(sx, sy), mattePalette);
                    if (candidateDistance > foregroundDistance) {
                        foreground = edgeAt(sx, sy);
                        foregroundDistance = candidateDistance;
                    }
                }
            }

            if (foregroundDistance < minimumForegroundDistance) {
                at(x, y) = 0;
                continue;
            }

            const auto matte = NearestMatte(pixel, mattePalette);
            const int channelDistances[]{
                std::abs(qRed(foreground) - qRed(matte)),
                std::abs(qGreen(foreground) - qGreen(matte)),
                std::abs(qBlue(foreground) - qBlue(matte)),
            };
            const int channel = static_cast<int>(std::distance(
                std::begin(channelDistances),
                std::max_element(std::begin(channelDistances), std::end(channelDistances))));
            const int observed[]{qRed(pixel), qGreen(pixel), qBlue(pixel)};
            const int matteChannels[]{qRed(matte), qGreen(matte), qBlue(matte)};
            const int foregroundChannels[]{qRed(foreground), qGreen(foreground), qBlue(foreground)};
            const int denominator = foregroundChannels[channel] - matteChannels[channel];
            const int alpha =
                denominator == 0
                    ? 255
                    : std::clamp(
                          (observed[channel] - matteChannels[channel]) * 255 / denominator, 0, 255);
            int outputRed = qRed(foreground), outputGreen = qGreen(foreground);
            int outputBlue = qBlue(foreground);
            const auto [minimumChannel, maximumChannel] =
                std::minmax({outputRed, outputGreen, outputBlue});
            const bool foregroundHasSpill =
                chromaMatte && IsChromaSpill(foreground, chromaMatteColor);
            if (chromaMatte && (maximumChannel - minimumChannel < 64 || foregroundHasSpill)) {
                // Chroma subsampling can tint otherwise neutral AirPods/Beats edges. Their nearby
                // opaque foreground is the reliable colour reference, so neutralise only that
                // low-saturation reference while preserving coloured LEDs and logos.
                outputRed = outputGreen = outputBlue = qGray(foreground);
            }
            at(x, y) = qPremultiply(qRgba(outputRed, outputGreen, outputBlue, alpha));
        }
    }

    // Compression can leave detached one-pixel strips and specks that are not connected to any
    // device surface (notably beside the Pro 3 case). Remove only tiny alpha islands; separate
    // earbuds and cases remain orders of magnitude larger than this scale-relative threshold.
    std::vector<bool> visited(static_cast<size_t>(width) * height);
    std::vector<std::pair<int, int>> component;
    component.reserve(512);
    const int minimumArea = (std::max)(16, width * height / kMinimumForegroundAreaDivisor);
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            if (visited[index(x, y)] || qAlpha(at(x, y)) < kForegroundIslandAlpha) {
                continue;
            }
            component.clear();
            stack.clear();
            stack.emplace_back(x, y);
            visited[index(x, y)] = true;
            while (!stack.empty()) {
                const auto [cx, cy] = stack.back();
                stack.pop_back();
                component.emplace_back(cx, cy);
                for (int dy = -1; dy <= 1; ++dy) {
                    for (int dx = -1; dx <= 1; ++dx) {
                        if (dx == 0 && dy == 0) {
                            continue;
                        }
                        const int nx = cx + dx, ny = cy + dy;
                        if (nx < 0 || nx >= width || ny < 0 || ny >= height ||
                            visited[index(nx, ny)] || qAlpha(at(nx, ny)) < kForegroundIslandAlpha)
                        {
                            continue;
                        }
                        visited[index(nx, ny)] = true;
                        stack.emplace_back(nx, ny);
                    }
                }
            }
            if (static_cast<int>(component.size()) < minimumArea) {
                for (const auto [cx, cy] : component) {
                    at(cx, cy) = 0;
                }
            }
        }
    }
}

} // namespace Detail

int main(int argc, char *argv[])
{
    if (argc != 3) {
        std::cerr << "usage: knockout WIDTH HEIGHT < rgba-frames > rgba-frames\n";
        return 2;
    }
    const int width = std::atoi(argv[1]);
    const int height = std::atoi(argv[2]);
    if (width <= 0 || height <= 0) {
        std::cerr << "invalid frame size\n";
        return 2;
    }

    const auto frameBytes = static_cast<size_t>(width) * height * 4;
    std::vector<unsigned char> buffer(frameBytes);
    for (;;) {
        const auto read = std::fread(buffer.data(), 1, frameBytes, stdin);
        if (read == 0) {
            break;
        }
        if (read != frameBytes) {
            std::cerr << "truncated frame\n";
            return 1;
        }
        QImage frame{buffer.data(), width, height, width * 4, QImage::Format_RGBA8888};
        QImage keyed = frame.convertToFormat(QImage::Format_ARGB32_Premultiplied);
        Detail::KnockOutAnimationBackground(keyed);
        const QImage output = keyed.convertToFormat(QImage::Format_RGBA8888);
        for (int y = 0; y < height; ++y) {
            if (std::fwrite(output.constScanLine(y), 1, static_cast<size_t>(width) * 4, stdout) !=
                static_cast<size_t>(width) * 4)
            {
                std::cerr << "write failed\n";
                return 1;
            }
        }
    }
    return 0;
}
