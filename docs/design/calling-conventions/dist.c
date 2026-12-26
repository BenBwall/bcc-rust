int __attribute__((intel_ocl_bicc)) conv(int); int g = _Generic(conv, int (*)(int): 1, default: 2);
