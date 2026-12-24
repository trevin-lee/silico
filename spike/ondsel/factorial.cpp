// DifferenceOperator.cpp takes its factorials from tgamma, which isn't exact on every platform
// and isn't in Silico's libm shim. Every argument is a whole number, so a product is exact.
// A file of its own, so no header's declaration of tgamma is in sight.
extern "C" double tgamma(double x) {
    double f = 1;
    for (double i = 2; i < x; i++) f *= i;
    return f;
}
