con <- file("target/panel.bin", "rb")
raw <- readBin(con, "double", n=file.info("target/panel.bin")$size/8)
close(con)
n <- length(raw)/45
dim(raw) <- c(n,15,3)
days <- n-256
# Window columns in R correspond to curve dates, rows to scenarios.
index <- outer(1:256, 1:days, "+")
dates <- (257:n)
quality <- function() {
  out <- matrix(0,2,days)
  for (g in 1:2) {
    best <- -Inf
    fixed <- -Inf
    for (j in if (g==1) 1:9 else 10:15) {
      y <- raw[,j,2][index] + rep(raw[dates,j,1], each=256)
      disc <- (1+y/2)^(-2*(15+j))
      ann <- (1-disc)/(y/2)
      ann[y==0] <- 2*(15+j)
      pnl <- rep(raw[dates,j,3], each=256) - (100*disc+2*ann)
      dim(pnl) <- c(256,days)
      best <- pmax(pnl,best)
      fixed <- pmax(colMeans(pnl),fixed)
    }
    out[g,] <- pmax(colMeans(best)-fixed,0)
  }
  out
}
for (i in 1:11) {
  start <- proc.time()[["elapsed"]]
  result <- quality()
  elapsed <- proc.time()[["elapsed"]]-start
  if (i>2) message(sprintf("%.0f",elapsed*1e9))
}
con <- file("target/r.bin","wb")
writeBin(as.vector(result),con)
close(con)
