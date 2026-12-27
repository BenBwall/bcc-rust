// The x86 subtarget features LLVM ends with for a processor and a feature
// string: for each line "CPU<TAB>FEATURES" on standard input, the names of
// the features `MCSubtargetInfo` has on after LLVM applies the string and
// its implications (`ToggleFeature`), separated by spaces, one line each.
// Built and run by scripts/measure_x86_processors.py against the pinned
// LLVM, for `src/target/x86_features/processors/llvm.rs`.
#include "llvm/MC/MCSubtargetInfo.h"
#include "llvm/MC/TargetRegistry.h"
#include "llvm/Support/TargetSelect.h"
#include "llvm/TargetParser/Triple.h"
#include <iostream>
#include <memory>
#include <string>

int main() {
  LLVMInitializeX86TargetInfo();
  LLVMInitializeX86TargetMC();
  llvm::Triple triple("x86_64-unknown-linux-gnu");
  std::string error;
  const llvm::Target *target = llvm::TargetRegistry::lookupTarget(triple, error);
  if (!target) {
    std::cerr << error << "\n";
    return 1;
  }
  std::string line;
  while (std::getline(std::cin, line)) {
    auto tab = line.find('\t');
    std::string cpu = line.substr(0, tab);
    std::string features = tab == std::string::npos ? "" : line.substr(tab + 1);
    std::unique_ptr<llvm::MCSubtargetInfo> info(
        target->createMCSubtargetInfo(triple, cpu, features));
    std::string out;
    for (const auto &feature : info->getAllProcessorFeatures())
      if (info->getFeatureBits().test(feature.Value)) {
        out += feature.key();
        out += ' ';
      }
    std::cout << out << "\n" << std::flush;
  }
}
